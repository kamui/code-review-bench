# grouping-django-cursor

[Full blind decision card](D1-blind.txt)

## Django D1 — Same problem or separate problem?

**Existing problem GT-v10**

Django's documentation fails to warn developers that pooled database connections retain settings changed by previous users, such as time zones and database roles.

**New finding**

A developer starts reading database results using an iterator. Before finishing, they close the connection, returning it to the pool.

Another borrower receives that connection. The original iterator can still fetch results and close its database cursor while the second borrower is using the connection.

We reproduced this behavior locally.

| Experimental fix | Settings retained | Old cursor usable |
|---|---|---|
| None | Yes | Yes |
| Reset settings | No | Yes |
| Close cursors | Yes | No |
| Reset entire session | No | No |

The experiment did not establish that another user could access the original user's data.

**How would you classify the cursor behavior?**

- **A — Same problem.** Both concern session state surviving connection reuse.
- **B — Separate problem.** The cursor behavior is a distinct fault from the missing documentation warning.
- **C — Not a problem.**
- **D — Cannot tell.**

We'll consider eligibility and severity separately.

## Owner clarification

> Need more info, does the new finding issue occur only with pooled db connections?

**Yes. In our tests, the issue occurred only with connection pooling enabled.**

| Scenario | Old iterator after closing connection |
|---|---|
| Before the PR, without pooling | Failed as expected |
| After the PR, without pooling | Failed as expected |
| After the PR, with pooling | Successfully fetched another row |

The reason is how Django handles `close()`.

- **Without pooling**, Django closes the physical database connection, destroying the cursor.
- **With pooling**, Django returns the physical connection to the pool, leaving the cursor alive and accessible through the original iterator.

This behavior is introduced by the PR's pooling implementation.

One important distinction for your ruling is that GT-v10 concerns settings developers explicitly changed. In this new finding, **Django itself creates the cursor during ordinary use of its iterator API.** The developer doesn't need to modify any database session settings.

## Owner answer

> then it sounds like A, it has to do with retained settings when reusing connections in a db connection pool
