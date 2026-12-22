# Summarize `security find-identity KEYCHAIN` without repeating anything from
# it. Names, hashes and team IDs are read but never printed: counts only.
# Input variables: policy (label) and team.
/Matching identities/ { matching = 1; next }
/Valid identities only/ { matching = 0 }
matching && /^[[:space:]]*[0-9]+\)/ {
  total++
  name = $0
  sub(/^[^"]*"/, "", name)
  sub(/"[^"]*$/, "", name)
  devid = index(name, "Developer ID Application:") == 1
  matches_team = index(name, "(" team ")") > 0
  if (devid) developer_id++
  else if (index(name, "Apple Development:") == 1) development++
  else if (index(name, "Apple Distribution:") == 1) distribution++
  else other_type++
  if (matches_team) team_match++
  if (devid && matches_team) both++
  if ($0 !~ /\(CSSMERR_[A-Z_]+\)[[:space:]]*$/) usable++
  else if ($0 ~ /CSSMERR_TP_CERT_EXPIRED/) expired++
  else if ($0 ~ /CSSMERR_TP_CERT_REVOKED/) revoked++
  else if ($0 ~ /CSSMERR_TP_NOT_TRUSTED/) untrusted++
  else other_error++
}
/valid identities found/ { valid = $1 }
END {
  printf "Identity diagnostics (%s): total=%d valid=%d unflagged=%d expired=%d revoked=%d untrusted=%d other_error=%d\n",
    policy, total, valid, usable, expired, revoked, untrusted, other_error
  printf "Identity diagnostics (%s): developer_id_application=%d apple_development=%d apple_distribution=%d other_type=%d team_match=%d developer_id_and_team=%d\n",
    policy, developer_id, development, distribution, other_type, team_match, both
}
