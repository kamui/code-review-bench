set -euo pipefail
umask 077
q=$(echo "$HOME"/.t3/bench-cache/grading-bases/q-soba-195.*/clone)
go="$HOME/.local/share/mise/installs/go/1.27.5"
cache="$q/../clone-cache/gomodcache"
src="$cache/github.com/jonhadfield/githosts-utils/v2@v2.1.2"
for h in c77f548c 136a4850; do git -C "$q" show "$h:go.mod"|rg 'githosts-utils/v2 v2.1.2$'; done
bwrap --unshare-net --unshare-pid --die-with-parent --clearenv --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 --proc /proc --dev /dev --tmpfs /tmp --setenv HOME /tmp --setenv PATH /go/bin:/usr/local/bin:/usr/bin:/bin --ro-bind "$go" /go --ro-bind "$cache" /mods --ro-bind "$src" /source --ro-bind "$A/impact-mod" /module --ro-bind "$A/impact-probe.go" /test.go --setenv GOMODCACHE /mods --setenv GOPROXY off --setenv GOTOOLCHAIN local --setenv GOCACHE /tmp/cache --setenv GOMAXPROCS 3 --chdir /tmp -- sh -ec '
 mkdir probe; cd probe; cp /module/go.mod /module/go.sum .; for f in /source/*.go; do case "$f" in *_test.go) continue;; esac; cp "$f" .; done
 cp /test.go proof_test.go
 go test -vet=off -mod=readonly -run TestProviderImpact -count=1 -v .'

