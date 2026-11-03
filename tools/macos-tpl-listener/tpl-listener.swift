// This Swift draft is superseded by tpl-listener.m (Objective-C).
//
// The Swift IOKit bindings for this task are awkward: `IORegistryEntryGetPath`
// and `IORegistryEntryCreatePath` are not exposed with the signatures the
// C API documents, and the matching-notification callback has a different
// arity in Swift than in C. The Objective-C implementation in tpl-listener.m
// uses the IOKit API exactly as documented and compiles with clang directly.
//
//     clang -O2 -framework Foundation -framework IOKit -o tpl-listener tpl-listener.m
//
// The file is kept as a record of the attempt, not as a build input.
