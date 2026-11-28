// auparams - print an Audio Unit's parameter list as JSON (FL2Logic, KNOWN-BUGS 39).
//
//   auparams <type> <subtype> <manufacturer>      e.g.  auparams aufx dely appl
//
// Output: {"params":[{"id":32,"name":"Mix","min":0,"max":100,"default":50,"unit":2,"flags":...}, ...]}
// or {"error":"..."} with a non-zero exit code. The converter runs it in a separate process with a timeout,
// so a plug-in that hangs or crashes while opening cannot take FL2Logic down with it.
import AudioToolbox
import Foundation

func fourcc(_ s: String) -> OSType {
    var r: OSType = 0
    for c in s.utf8.prefix(4) { r = (r << 8) | OSType(c) }
    return r
}

func fail(_ msg: String, _ code: Int32) -> Never {
    FileHandle.standardOutput.write("{\"error\":\"\(msg)\"}".data(using: .utf8)!)
    exit(code)
}

let args = CommandLine.arguments
if args.count < 4 { fail("usage: auparams type subtype manufacturer", 1) }
var desc = AudioComponentDescription(componentType: fourcc(args[1]), componentSubType: fourcc(args[2]),
                                     componentManufacturer: fourcc(args[3]), componentFlags: 0, componentFlagsMask: 0)
guard let comp = AudioComponentFindNext(nil, &desc) else { fail("component not found", 2) }
var instance: AudioComponentInstance?
let openStatus = AudioComponentInstanceNew(comp, &instance)
guard openStatus == noErr, let au = instance else { fail("could not open (status \(openStatus))", 3) }

var size: UInt32 = 0
var writable: DarwinBoolean = false
var ids: [AudioUnitParameterID] = []
if AudioUnitGetPropertyInfo(au, kAudioUnitProperty_ParameterList, kAudioUnitScope_Global, 0, &size, &writable) == noErr,
   size > 0 {
    ids = [AudioUnitParameterID](repeating: 0, count: Int(size) / MemoryLayout<AudioUnitParameterID>.size)
    if AudioUnitGetProperty(au, kAudioUnitProperty_ParameterList, kAudioUnitScope_Global, 0, &ids, &size) != noErr {
        ids = []
    }
}

var out: [[String: Any]] = []
for pid in ids {
    var info = AudioUnitParameterInfo()
    var isz = UInt32(MemoryLayout<AudioUnitParameterInfo>.size)
    if AudioUnitGetProperty(au, kAudioUnitProperty_ParameterInfo, kAudioUnitScope_Global, pid, &info, &isz) != noErr {
        continue
    }
    var name = ""
    if info.flags.contains(.flag_HasCFNameString), let cf = info.cfNameString {
        name = cf.takeUnretainedValue() as String
        if info.flags.contains(.flag_CFNameRelease) { cf.release() }
    } else {
        name = withUnsafeBytes(of: info.name) { raw in
            String(decoding: raw.prefix(while: { $0 != 0 }), as: UTF8.self)
        }
    }
    out.append(["id": Int(pid), "name": name, "min": Double(info.minValue), "max": Double(info.maxValue),
                "default": Double(info.defaultValue), "unit": Int(info.unit.rawValue), "flags": Int(info.flags.rawValue)])
}
AudioComponentInstanceDispose(au)
let data = try JSONSerialization.data(withJSONObject: ["params": out], options: [])
FileHandle.standardOutput.write(data)
exit(0)
