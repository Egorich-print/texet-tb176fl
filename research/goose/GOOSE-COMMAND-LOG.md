# Command log

1. `git clone --depth 1 https://github.com/aardappel/goose.git /tmp/goose-src` → exit 0
2. `cmake -S /tmp/goose-src -B /tmp/goose-src/build -DCMAKE_BUILD_TYPE=Release` → exit 0
3. `cmake --build /tmp/goose-src/build --parallel 4` → exit 0 (built goose)
4. `/tmp/goose-src/build/goose --help` → exit 0
5. `/tmp/goose-src/build/goose help c` → exit 0
6. first compile `parser.goose` with `&mut` → exit 1 (syntax error)
7. fixed to `&`; compile → exit 0, parser.c (108417 bytes)
8. emit runtime → exit 0, runtime.c (193462 bytes)
9. standalone compile → exit 0, parser_standalone.c
10. `clang --target=armv7-none-eabi -c parser_standalone.c` → exit 1 (`'string.h' file not found`, plus many OS headers)
