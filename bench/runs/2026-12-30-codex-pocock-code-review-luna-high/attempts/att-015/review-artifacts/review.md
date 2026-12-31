## Standards

No findings. The changed lines do not violate a documented code-style rule, and no applicable baseline smell was found.

## Spec

No findings. The diff removes the scheduler core-validation import and its import restriction, adds a local limit of `1024`, and uses it in `truncateMessage`. The existing `NoteLengthLimit` is also `1024`, matching the stated PR intent.

Summary: Standards: 0 findings (worst: none); Spec: 0 findings (worst: none).
