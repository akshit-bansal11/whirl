#!/usr/bin/env bash
# Makes a self-signed code signing certificate: <dir>/whirl-signing.p12 and <dir>/password.txt.
#   scripts/mac/cert.sh <dir> <days>
# CI makes a throwaway one for each run. The one releases are signed with was made once with this
# script and lives in the secrets of the `release` environment.
set -euo pipefail
openssl=${OPENSSL:-openssl}
umask 077
mkdir -p "$1"
cd "$1"
if [ -e whirl-signing.p12 ]; then echo "whirl-signing.p12 exists: not overwritten" >&2; exit 1; fi
cat > cert.cnf <<'CNF'
[req]
distinguished_name = dn
x509_extensions = v3
prompt = no
[dn]
CN = Whirl
[v3]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
subjectKeyIdentifier = hash
CNF
"$openssl" rand -hex 32 | tr -d '\r\n' > password.txt
# Read from the environment, so that it is never on a command line.
WHIRL_PASSWORD=$(cat password.txt)
export WHIRL_PASSWORD
"$openssl" req -x509 -newkey rsa:3072 -sha256 -days "$2" -config cert.cnf -passout env:WHIRL_PASSWORD -keyout whirl-signing.key -out whirl-signing.crt 2>/dev/null
# The old ciphers: macOS's own tools cannot read the new ones.
"$openssl" pkcs12 -export -name Whirl -inkey whirl-signing.key -passin env:WHIRL_PASSWORD -in whirl-signing.crt -out whirl-signing.p12 \
  -certpbe PBE-SHA1-3DES -keypbe PBE-SHA1-3DES -macalg sha1 -passout env:WHIRL_PASSWORD
