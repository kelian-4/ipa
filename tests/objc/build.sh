set -e
cd "$(dirname "$0")"
clang --target=arm64-apple-ios16.0 -fno-objc-arc -c greeter.m -o greeter.o
ld64.lld-18 -arch arm64 -platform_version ios 16.0 16.0 -e _main -undefined dynamic_lookup -fixup_chains -o greeter greeter.o
