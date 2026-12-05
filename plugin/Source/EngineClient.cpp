#include "EngineClient.h"

using namespace juce;

static const String kBaseUrl { "http://127.0.0.1:8765" };

//==============================================================================
JobResult JobResult::fromJson (const var& v)
{
    JobResult r;
    if (! v.isObject())
    {
        r.error = "Engine returned no result";
        return r;
    }
    r.ok = true;
    r.input = File (v["input"].toString());
    r.outputDir = File (v["output_dir"].toString());
    r.allParts = File (v["all_parts_midi"].toString());
    r.bpm = (double) v["bpm"];
    r.engineUsed = v["separation"].toString();

    auto key = v["key"];
    r.key = key["key"].toString();
    r.relativeKey = key["relative"].toString();
    r.keyConfidence = (float) (double) key["confidence"];

    auto tempo = v["tempo"];
    if (tempo.isObject())
    {
        r.detectedBpm = (double) tempo["detected_bpm"];
        r.usedDawTempo = (bool) tempo["used_daw_tempo"];
        r.beatsPerBar = tempo["beats_per_bar"].isVoid() ? 0 : (int) tempo["beats_per_bar"];
    }
    if (auto* w = v["warnings"].getArray())
        for (auto& s : *w)
            r.warnings.add (s.toString());

    if (auto* parts = v["parts"].getArray())
    {
        for (auto& p : *parts)
        {
            PartInfo part;
            part.name = p["name"].toString();
            part.instrument = p["instrument"].toString();
            part.midi = File (p["midi"].toString());
            if (p["stem"].isString())
                part.stem = File (p["stem"].toString());
            part.notes = (int) p["notes"];
            part.program = (int) p["program"];
            part.isDrum = (bool) p["is_drum"];
            if (auto* range = p["range"].getArray(); range != nullptr && range->size() == 2)
            {
                part.lowNote = (int) range->getReference (0);
                part.highNote = (int) range->getReference (1);
            }
            r.parts.add (part);
        }
    }
    return r;
}

//==============================================================================
EngineClient::EngineClient() : Thread ("TrueMIDI engine client")
{
    startThread (Priority::low);
}

EngineClient::~EngineClient()
{
    signalThreadShouldExit();
    wake.signal();
    stopThread (4000);
}

File EngineClient::engineFolder()
{
#if JUCE_MAC
    // The .pkg installer's engine ships the models built in: always prefer it.
    File system ("/Library/Application Support/TrueMIDI/engine");
    if (system.getChildFile ("run.sh").existsAsFile() && system.getChildFile ("models").isDirectory())
        return system;
#endif
    // a per-user install (install_engine.sh, developer builds)
    auto user = File::getSpecialLocation (File::userApplicationDataDirectory)
#if JUCE_MAC
        .getChildFile ("Application Support")
#endif
        .getChildFile ("TrueMIDI").getChildFile ("engine");
    if (user.getChildFile ("run.sh").existsAsFile())
        return user;
#if JUCE_MAC
    if (system.getChildFile ("run.sh").existsAsFile())
        return system;
#endif
    return user;
}

File EngineClient::launcherScript() { return engineFolder().getChildFile ("run.sh"); }

void EngineClient::submit (const File& input, const JobOptions& options)
{
    {
        const ScopedLock sl (lock);
        pendingInput = input;
        pendingOptions = options;
        hasPending = true;
        state.jobRunning = true;
        state.progress = 0;
        state.message = "Starting...";
    }
    wake.signal();
}

void EngineClient::saveHfToken (const String& token)
{
    {
        const ScopedLock sl (lock);
        pendingToken = token.trim();
        state.tokenState = 1;
        state.tokenMessage = "Saving token...";
    }
    wake.signal();
}

void EngineClient::stopEngine()
{
    {
        const ScopedLock sl (lock);
        pendingStop = true;
    }
    wake.signal();
}

void EngineClient::runTokenSave (const String& token)
{
    auto fail = [this] (const String& msg)
    {
        const ScopedLock sl (lock);
        state.tokenState = 3;
        state.tokenMessage = msg;
    };
    if (! ensureRunning())
        return fail ("Engine is not running");
    DynamicObject::Ptr body = new DynamicObject();
    body->setProperty ("token", token);
    auto v = request ("/hf_login", JSON::toString (var (body.get())), 30000);
    if (! v.isObject())
        return fail ("No answer from the engine");
    if (! (bool) v["ok"])
        return fail (v["error"].toString());
    const ScopedLock sl (lock);
    state.tokenState = 2;
    state.tokenMessage = v["message"].toString();
}

EngineClient::Snapshot EngineClient::getSnapshot() const
{
    const ScopedLock sl (lock);
    return state;
}

void EngineClient::setStatus (Status s, const String& msg)
{
    const ScopedLock sl (lock);
    state.status = s;
    if (msg.isNotEmpty())
        state.message = msg;
}

var EngineClient::request (const String& path, const String& postJson, int timeoutMs, int* statusCode)
{
    const bool isPost = postJson.isNotEmpty();
    URL url (kBaseUrl + path);
    if (isPost)
        url = url.withPOSTData (postJson);

    int code = 0;
    auto stream = url.createInputStream (
        URL::InputStreamOptions (isPost ? URL::ParameterHandling::inPostData : URL::ParameterHandling::inAddress)
            .withConnectionTimeoutMs (timeoutMs)
            .withExtraHeaders (isPost ? "Content-Type: application/json" : "")
            .withStatusCode (&code));
    if (statusCode != nullptr)
        *statusCode = code;
    if (stream == nullptr)
        return {};
    return JSON::parse (stream->readEntireStreamAsString());
}

bool EngineClient::checkHealth()
{
    auto v = request ("/health", {}, 800);
    if (! v.isObject() || ! (bool) v["ok"])
        return false;
    const ScopedLock sl (lock);
    state.muscriptorInstalled = (bool) v["engines"]["muscriptor"];
    return true;
}

bool EngineClient::ensureRunning()
{
    if (checkHealth())
        return true;

    auto script = launcherScript();
    if (! script.existsAsFile())
    {
        setStatus (Status::offline, "Engine not installed. Run install_engine.sh (see README).");
        return false;
    }

    // don't spam launches: one attempt every 20 s
    auto now = Time::getMillisecondCounter();
    if (lastLaunchAttempt == 0 || now - lastLaunchAttempt > 20000)
    {
        lastLaunchAttempt = now;
        setStatus (Status::starting, "Starting engine...");
        // run.sh detaches the server (nohup ... &) and returns immediately
        ChildProcess launcher;
        launcher.start (StringArray { "/bin/bash", script.getFullPathName() }, 0);
        launcher.waitForProcessToFinish (5000);
    }

    for (int i = 0; i < 120 && ! threadShouldExit(); ++i) // up to 60 s for first start
    {
        if (checkHealth())
            return true;
        wait (500);
    }
    setStatus (Status::offline, "Engine did not start. See ~/Library/Logs/TrueMIDI/engine.log");
    return false;
}

void EngineClient::run()
{
    while (! threadShouldExit())
    {
        bool doJob = false;
        File input;
        JobOptions options;
        String token;
        bool doStop = false;
        {
            const ScopedLock sl (lock);
            token = pendingToken;
            pendingToken.clear();
            doStop = pendingStop && ! state.jobRunning;
            pendingStop = false;
            if (hasPending)
            {
                doJob = true;
                hasPending = false;
                input = pendingInput;
                options = pendingOptions;
            }
        }

        if (doStop)
        {
            request ("/shutdown", "{}", 2000); // network call outside the lock
            const ScopedLock sl (lock);
            state.status = Status::sleeping;
            state.message = "Engine stopped";
            continue;
        }
        if (token.isNotEmpty())
        {
            runTokenSave (token);
            continue;
        }
        if (doJob)
        {
            runJob (input, options);
            continue;
        }

        // idle: keep the status light up to date
        auto ok = checkHealth();
        {
            const ScopedLock sl (lock);
            if (! state.jobRunning && state.status != Status::starting)
                state.status = ok ? Status::ready
                                  : (launcherScript().existsAsFile() ? Status::sleeping : Status::offline);
        }
        wake.wait (ok ? 3000 : 5000);
    }
}

void EngineClient::runJob (const File& input, const JobOptions& o)
{
    auto finish = [this] (JobResult r)
    {
        const ScopedLock sl (lock);
        state.result = std::move (r);
        state.resultVersion++;
        state.jobRunning = false;
        state.progress = state.result.ok ? 1.0f : 0.0f;
        state.message = state.result.ok ? "Done" : state.result.error;
        state.status = Status::ready;
    };

    if (! ensureRunning())
    {
        JobResult r;
        r.error = getSnapshot().message;
        finish (r);
        const ScopedLock sl (lock);
        state.status = Status::offline;
        return;
    }
    setStatus (Status::busy, "Sending to engine...");

    DynamicObject::Ptr body = new DynamicObject();
    body->setProperty ("input_path", input.getFullPathName());
    body->setProperty ("engine", o.engine);
    body->setProperty ("model_size", o.modelSize);
    body->setProperty ("bpm_hint", o.bpmHint > 0 ? var (o.bpmHint) : var());
    body->setProperty ("align_to_daw", o.alignToDaw);
    body->setProperty ("quantize", o.quantize);
    body->setProperty ("estimate_velocity", o.estimateVelocity);
    if (! o.instruments.isEmpty())
    {
        Array<var> list;
        for (auto& s : o.instruments)
            list.add (s);
        body->setProperty ("instruments", list);
    }

    auto created = request ("/jobs", JSON::toString (var (body.get())), 5000);
    auto jobId = created["job_id"].toString();
    if (jobId.isEmpty())
    {
        JobResult r;
        r.error = "Engine rejected the job";
        finish (r);
        return;
    }

    int failures = 0;
    while (! threadShouldExit())
    {
        wait (500);
        auto job = request ("/jobs/" + jobId, {}, 3000);
        if (! job.isObject())
        {
            if (++failures > 20)
            {
                JobResult r;
                r.error = "Lost connection to the engine";
                finish (r);
                return;
            }
            continue;
        }
        failures = 0;
        auto status = job["status"].toString();
        {
            const ScopedLock sl (lock);
            state.progress = (float) (double) job["progress"];
            state.message = job["message"].toString();
        }
        if (status == "done")
        {
            finish (JobResult::fromJson (job["result"]));
            return;
        }
        if (status == "error")
        {
            JobResult r;
            r.error = job["error"].toString();
            if (r.error.containsIgnoreCase ("hugging") || r.error.containsIgnoreCase ("401")
                || r.error.containsIgnoreCase ("gated"))
                r.error += "\nPaste your Hugging Face token in the box above and press Save (see README).";
            finish (r);
            return;
        }
    }
}
