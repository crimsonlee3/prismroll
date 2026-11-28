// The AUv2 test fixture: a stereo pass-through effect, built as a `.component` by build.rs.
//
// Two jobs. First, it is a real Audio Unit — an `ausdk::AUEffectBase` with a factory function —
// so the host's AU path (registry lookup, `AudioComponentInstanceNew`, render callbacks) is
// exercised by a plug-in rather than by the CLAP fixture's stand-in. Second, it can **die**:
// a block whose first input sample is exactly 0.75 makes it abort. That is the crash the
// sandbox has to survive, and a magic sample (rather than an environment variable) makes it
// deterministic inside the plug-in's own process.
#include <AudioUnitSDK/AUEffectBase.h>

#include <cstdlib>
#include <cstring>

namespace {

constexpr float kCrashSample = 0.75f;

class Fixture final : public ausdk::AUEffectBase {
	using Base = ausdk::AUEffectBase;

public:
	explicit Fixture(AudioComponentInstance instance) : Base{ instance, true } {}

	OSStatus ProcessBufferLists(AudioUnitRenderActionFlags& /*flags*/, const AudioBufferList& in,
		AudioBufferList& out, UInt32 frames) AUSDK_RTSAFE override
	{
		for (UInt32 ch = 0; ch < in.mNumberBuffers && ch < out.mNumberBuffers; ++ch) {
			const auto* src = static_cast<const float*>(in.mBuffers[ch].mData);
			auto* dst = static_cast<float*>(out.mBuffers[ch].mData);
			if (src != nullptr && dst != nullptr && src != dst) {
				std::memcpy(dst, src, frames * sizeof(float));
			}
		}
		if (frames > 0 && in.mNumberBuffers > 0) {
			const auto* first = static_cast<const float*>(in.mBuffers[0].mData);
			if (first != nullptr && first[0] == kCrashSample) {
				std::abort();
			}
		}
		return noErr;
	}
};

} // namespace

AUSDK_COMPONENT_ENTRY(ausdk::AUBaseFactory, Fixture)
