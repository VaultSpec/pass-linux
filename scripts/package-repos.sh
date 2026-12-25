#!/usr/bin/env bash
# Builds the signed apt and dnf repositories from .deb and .rpm files.
#
#   scripts/package-repos.sh <packages dir> <site dir> <base url> <gpg key id>
#
# <packages dir> holds the .deb and .rpm files (any names). The site is static: serve <site dir> at <base url>.
#   deb/   apt: dists/stable/main/binary-{amd64,arm64}, pool/, Release signed as InRelease and Release.gpg
#   rpm/   dnf: the .rpm files (signed) and repodata/ (repomd.xml signed)
#   vaultspec.gpg, vaultspec.asc   the public key; vaultspec.repo   for /etc/yum.repos.d; index.html   how to add them
# Needs gpg with the secret key, apt-ftparchive (apt-utils), rpmsign (rpm) and createrepo_c. A passphrase, if the key
# has one, comes from GPG_PASSPHRASE.
set -euo pipefail

src=$(realpath "$1"); site=$2; base=${3%/}; key=$4
mkdir -p "$site" && site=$(realpath "$site")
gpg_args=(--batch --yes --local-user "$key")
if [ -n "${GPG_PASSPHRASE:-}" ]; then
  pass_file=$(mktemp) && trap 'rm -f "$pass_file"' EXIT
  printf '%s' "$GPG_PASSPHRASE" > "$pass_file"
  gpg_args+=(--pinentry-mode loopback --passphrase-file "$pass_file")
fi

# ─── apt ───
pool="$site/deb/pool/main/v/vaultspec-pass"
mkdir -p "$pool"
shopt -s nullglob
for deb in "$src"/*.deb; do
  name="$(dpkg-deb -f "$deb" Package)_$(dpkg-deb -f "$deb" Version)_$(dpkg-deb -f "$deb" Architecture).deb"
  cp "$deb" "$pool/$name"
done
cd "$site/deb"
for arch in amd64 arm64; do
  mkdir -p "dists/stable/main/binary-$arch"
  apt-ftparchive --arch "$arch" packages pool > "dists/stable/main/binary-$arch/Packages"
  gzip -9kf "dists/stable/main/binary-$arch/Packages"
done
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=VaultSpec -o APT::FTPArchive::Release::Label=VaultSpec \
  -o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
  -o APT::FTPArchive::Release::Architectures="amd64 arm64" -o APT::FTPArchive::Release::Components=main \
  -o APT::FTPArchive::Release::Description="VaultSpec Pass" \
  release dists/stable > dists/stable/Release.tmp
mv dists/stable/Release.tmp dists/stable/Release
gpg "${gpg_args[@]}" --clearsign -o dists/stable/InRelease dists/stable/Release
gpg "${gpg_args[@]}" --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release

# ─── dnf ───
mkdir -p "$site/rpm"
for rpm in "$src"/*.rpm; do
  name=$(rpm -qp --qf '%{NAME}-%{VERSION}-%{RELEASE}.%{ARCH}.rpm' "$rpm" 2>/dev/null)
  cp "$rpm" "$site/rpm/$name"
done
rpms=("$site"/rpm/*.rpm)
if [ ${#rpms[@]} -gt 0 ]; then
  extra="--batch --pinentry-mode loopback"
  [ -n "${GPG_PASSPHRASE:-}" ] && extra+=" --passphrase-file $pass_file"
  rpmsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" --define "_gpg_sign_cmd_extra_args $extra" --addsign "${rpms[@]}" > /dev/null
fi
createrepo_c --quiet --update "$site/rpm"
gpg "${gpg_args[@]}" --armor --detach-sign -o "$site/rpm/repodata/repomd.xml.asc" "$site/rpm/repodata/repomd.xml"

# ─── The key and how to add the repositories ───
gpg --batch --yes --export "$key" > "$site/vaultspec.gpg"
gpg --batch --yes --armor --export "$key" > "$site/vaultspec.asc"
cat > "$site/vaultspec.repo" <<EOF
[vaultspec]
name=VaultSpec
baseurl=$base/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$base/vaultspec.asc
EOF
cat > "$site/index.html" <<EOF
<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>VaultSpec Pass for Linux: package repositories</title>
<style>body{font:16px/1.55 system-ui,sans-serif;max-width:46rem;margin:3rem auto;padding:0 1.25rem;color:#1d1d1f}
pre{background:#f5f5f7;padding:.9rem 1rem;border-radius:10px;overflow-x:auto;font-size:14px}h2{margin-top:2rem}</style>
<h1>VaultSpec Pass for Linux</h1>
<p>Add the repository once, then updates arrive with your system's own updates. Packages are signed with the key
<code>$(gpg --batch --with-colons --fingerprint "$key" | awk -F: '/^fpr:/ {print $10; exit}')</code>.</p>
<h2>Debian, Ubuntu, Kali, Mint</h2>
<pre>curl -fsSL $base/vaultspec.gpg | sudo tee /usr/share/keyrings/vaultspec.gpg &gt; /dev/null
echo "deb [signed-by=/usr/share/keyrings/vaultspec.gpg] $base/deb stable main" | sudo tee /etc/apt/sources.list.d/vaultspec.list
sudo apt update &amp;&amp; sudo apt install vaultspec-pass</pre>
<h2>Fedora, RHEL, openSUSE</h2>
<pre>sudo curl -fsSL -o /etc/yum.repos.d/vaultspec.repo $base/vaultspec.repo
sudo dnf install vaultspec-pass</pre>
<p>openSUSE: <code>sudo zypper addrepo $base/vaultspec.repo &amp;&amp; sudo zypper install vaultspec-pass</code></p>
</html>
EOF
echo "Repositories built in $site"
