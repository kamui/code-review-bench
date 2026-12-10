# Source review evidence

- Base: 6bb42350227f0a714f4730165e7ba622c69bd99e; head: d9cf69d74a25a209e79c7061ff86a14ab4b4b634. Clean checkout at review start.
- pkg/apis/core/validation/events.go:37 defines NoteLengthLimit = 1024; schedule_one.go:61 defines the same untyped integer locally.
- The old local max inferred int from the same untyped constant; comparison, slicing, suffix, and output length are equivalent for every input string.
- schedule_one.go:838-839 sends the truncated error as a FailedScheduling event; full pod condition message remains unchanged.
- events.go:183 enforces the same byte-length limit for the API event message.
- Text search under pkg/scheduler found no remaining actual imports of core/validation, only comments.
- .import-restrictions still permits the existing specific dependencies and forbids unmatched k8s.io/kubernetes imports; removing the old allow rule tightens the guard.
- No tracked CODING_STANDARDS.md or docs/plans files found. Repository instruction-file criteria excluded by explicit review policy. No plan supplied.
- No behavior change or concrete missing test scenario was identified. Existing multibyte slicing semantics are unchanged.
