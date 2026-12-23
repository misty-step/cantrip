"""Audit the unsigned product against the proposed ASC answers. No network or devices."""
import plistlib
import sys
from pathlib import Path

source = Path(__file__).resolve().parents[1] / "App"
app = Path(sys.argv[1])
manifest = plistlib.loads((app / "PrivacyInfo.xcprivacy").read_bytes())
assert manifest["NSPrivacyTracking"] is False and manifest["NSPrivacyTrackingDomains"] == []
prefix = "NSPrivacyCollectedDataType"
expected = {
    "AudioData": {"AppFunctionality", "Other"},
    "OtherUserContent": {"AppFunctionality", "Other"},
    "UserID": {"AppFunctionality"},
    "DeviceID": {"AppFunctionality"},
    "ProductInteraction": {"AppFunctionality", "Other"},
    "OtherDataTypes": {"AppFunctionality"},
}
for entry in manifest[prefix + "s"]:
    assert entry[prefix + "Linked"] is True and entry[prefix + "Tracking"] is False
    purposes = expected.pop(entry[prefix].removeprefix(prefix))
    assert set(entry[prefix + "Purposes"]) == {prefix + "Purpose" + p for p in purposes}
assert not expected, expected
assert {e["NSPrivacyAccessedAPIType"]: e["NSPrivacyAccessedAPITypeReasons"]
        for e in manifest["NSPrivacyAccessedAPITypes"]} == {
    "NSPrivacyAccessedAPICategoryUserDefaults": ["CA92.1"],
    "NSPrivacyAccessedAPICategoryFileTimestamp": ["C617.1"],
    "NSPrivacyAccessedAPICategorySystemBootTime": ["35F9.1"],
}
policy = (app / "iPhonePrivacy.txt").read_bytes()
assert policy == (source / "iPhonePrivacy.txt").read_bytes()
sections = policy.decode().split("\n\n")
assert len(set(sections)) == len(sections)
for term in ["Gemini Transcribe 1", "OpenRouter", "GPT-6.1 Terra", "Gemini Helium",
             "Delete account", "Forget account here", "hello@mistystep.io"]:
    assert term.encode() in policy, term
widget = app / "PlugIns/CantripWidgets.appex"
info = plistlib.loads((app / "Info.plist").read_bytes())
extension = plistlib.loads((widget / "Info.plist").read_bytes())
for key in ["CFBundleVersion", "CFBundleShortVersionString", "CantripRevision"]:
    assert info[key] == extension[key], key
binary = (app / info["CFBundleExecutable"]).read_bytes()
assert b"--sample-openrouter" not in binary and b"Simulated approval" not in binary
assert b"inkling" not in binary.lower() and b"inkling" not in policy.lower()
for route in (b"gemini-transcribe-1", b"openai/gpt-6.1-terra", b"google/gemini-helium"):
    assert route in binary, route
print("PASS privacy manifest, policy, route identifiers, simulator isolation and app/widget parity")
