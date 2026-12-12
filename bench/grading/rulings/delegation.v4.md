# Policy v4 adoption

On 2026-12-11 the owner chose Level B under ADR-0009 in [PR #593](https://github.com/kamui/code-review-bench/pull/593).

> 2. yes adopt it

The remaining question was whether to keep pre-existing admissions with the owner or let agents settle them when every agent agrees. The recommendation was to allow unanimous settlement and retain the 90% reconciliation bar. The owner answered:

> go with your recommendation for the last question

This reverses the 2026-11-13 reservation for pre-existing admissions only in rounds that pin adopted v4. The recommender and both blind assessors must agree. A split goes to the owner even if a majority tier would later meet its entry bar. Pre-existing raises and grouping remain with the owner.

## Adopted terms

The proposal at `cb4ac1e935942d6b23e569bf23ebf5a9f519ad1a` identifies the starting text.

- ADR-0009 SHA-256 `30632fca8637e55f4d685c8e0947154ed80ff7bbad60da4f7b7f69a009a48308`
- Policy v4 draft SHA-256 `46b6b7da99ac368e9bc913d20961f09a2f8602cee6dffa0c3615d26efea6fb03`

The adopted file disables the pre-existing admission panel and adds adoption metadata. All other gates and thresholds stand. Settlements are provisional until owner ratification. Enforcement requires #587 and a new round opening that pins this policy. Existing rounds, decisions and scores are unchanged.
