// One redaction for error text, run in the browser before a beacon leaves and
// again in the Worker before Sentry. Keep only what explains the failure.
const RULES = [
  [/\b[a-z][a-z\d+.-]*:\/\/\S+/gi, "<url>"],
  [/[^\s@<>()]+@[^\s@<>()]+/g, "<email>"],
  [/\b(bearer|basic|token|api[_-]?key|key|secret|password|passwd|auth\w*|session|cookie)(\s*[:=]\s*|\s+)\S+/gi, "$1 <redacted>"],
  // IPv6 (with an optional embedded IPv4) before IPv4.
  [/(?<![\w:])(?:[\da-f]{0,4}:){2,7}(?:\d{1,3}(?:\.\d{1,3}){3}|[\da-f]{1,4})?(?![\w:])/gi, m => /[\da-f]/i.test(m) ? "<ip>" : m],
  [/\b\d{1,3}(?:\.\d{1,3}){3}\b/g, "<ip>"],
  [/(?:\b[a-z]:\\|~\/|\/(?:Users|home|root|var|tmp|private|mnt|Volumes|opt|etc)\/)\S*/gi, "<path>"],
  [/\b(?=[\w-]*\d)(?=[\w-]*[a-z])[\w-]{16,}\b/gi, "<token>"],
  [/\d{4,}/g, "<n>"],
  [/[^\w .,:;'"()<>[\]{}=!?/-]/g, ""],
]

/** @param {unknown} value */
export function redact(value) {
  if (typeof value !== "string") return ""
  let text = value.slice(0, 1000)
  for (const [pattern, replacement] of RULES) text = text.replace(pattern, replacement)
  return text.slice(0, 160)
}
