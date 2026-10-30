# Goose evaluation setup

Goose compiler built from source at /tmp/goose-src (Apache-2.0). Binary: /tmp/goose-src/build/goose.

Experiment commands:

```
/tmp/goose-src/build/goose -o goose/experiments/parser.c goose/experiments/parser.goose
/tmp/goose-src/build/goose --emit-runtime goose/experiments/runtime.c
/tmp/goose-src/build/goose -o goose/experiments/parser_standalone.c --standalone goose/experiments/parser.goose
clang --target=armv7-none-eabi -c goose/experiments/parser_standalone.c  # fails: needs libc/OS headers
```
