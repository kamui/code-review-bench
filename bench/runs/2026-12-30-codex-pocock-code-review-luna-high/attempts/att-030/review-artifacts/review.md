## Standards

- **Low — `django/db/backends/postgresql/base.py:236`**: The changed comment says “Since we do not open the pool…”. Django’s coding style (`docs/internals/contributing/writing-code/coding-style.txt`, Python style) says to avoid “we” in comments. Rephrase this comment impersonally.

- **Low — `tests/backends/postgresql/tests.py:28`**: The changed comment says “we cannot easily change the pool connections.” Django’s coding style (`docs/internals/contributing/writing-code/coding-style.txt`, Python style) says to avoid “we” in comments. Rephrase this comment impersonally.

No other material documented-standard violations or baseline smells were found.

## Spec

No spec available.

Standards: 2 findings; worst: low severity (documented comment-style violation). Spec: 0 findings (no spec available).
