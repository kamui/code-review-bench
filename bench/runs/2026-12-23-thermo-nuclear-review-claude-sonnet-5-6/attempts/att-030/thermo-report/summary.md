# Audit of django/django#17914: PostgreSQL connection pool support

Range: `bcccea3ef31c777b73cba41a6255cd866bf87237..fad334e1a9b54ea1acb8cce02a25934c5acfe99f`.

This should not merge as it stands. With pooling on, the test runner can write to the non-test database, and `assume_role` cannot connect at all. One change to the shared base wrapper also regresses every backend, whether or not pooling is used.

No PostgreSQL server was available. The reproductions below run this checkout's code with the installed psycopg 3.3.6 and psycopg_pool 3.3.3, using a fake connection class in place of the server. The SQLite reproduction is real and was compared against `main`.

## [P1] The pool is cached by alias only, so tests can migrate, write to and flush the non-test database

**Where:** `django/db/backends/postgresql/base.py:202-241` and `345-348`; `django/db/backends/postgresql/creation.py:57-91`.

**Evidence:** `pool` copies `get_connection_params()`, including `dbname`, into the `ConnectionPool` the first time it is read. It then stores the pool in the class-level `_connection_pools[self.alias]`. After that, `get_new_connection(conn_params)` calls `self.pool.getconn()` and ignores `conn_params`. Later changes to `settings_dict` therefore have no effect.

`close_pool()` is called only from `_clone_test_db`, `_destroy_test_db` and `ensure_timezone`. `create_test_db()` calls `self.connection.close()` and then switches `NAME` to the test database (`django/db/backends/base/creation.py`). For a pooled connection, `close()` only returns the connection to the pool, and the pool survives the switch.

Two ways a pool for the original database can exist before the switch:

1. Any earlier query on the alias, such as one in `AppConfig.ready()`, or a `migrate` of another alias that reads this one through a router.
2. Django's own fallback in `_nodb_cursor` (`base.py:524-540`), used when the `postgres` database is not accessible. It builds a wrapper with `alias=self.alias`, not `NO_DB_ALIAS`, and `NAME` set to the real database. Test database creation itself therefore creates the pool for the real database.

I ran the real `create_test_db()` with `NAME="prod_db"`:

| Scenario | `settings_dict["NAME"]` afterwards | `migrate` actually ran against |
| --- | --- | --- |
| No earlier query | `test_prod_db` | `test_prod_db` |
| One earlier query | `test_prod_db` | `prod_db` |
| `postgres` database not accessible | `test_prod_db` | `prod_db` |

**Impact:** migrations, test fixtures and `TransactionTestCase` flushes (`TRUNCATE`) hit the real database, while logs and settings say the test database is in use. This can destroy data irreversibly.

**Same cause, parallel tests:** `setup_worker_connection()` changes `NAME` to the clone and calls `close()`, but never `close_pool()`. In all three scenarios, a worker query after `setup_worker_connection(1)` did not reach `test_prod_db_1`. It went to the database the pool was first built for. `set_as_test_mirror()` also rewrites `NAME` without discarding the pool.

**Direction:** do not reuse a pool whose connection parameters no longer match the wrapper's. Alternatively, discard the pool at every point where `NAME` changes, and keep the `_nodb_cursor` fallback out of the alias's pool.

## [P1] `assume_role` with `pool` deadlocks the pool workers, so no connection is ever obtained

**Where:** `django/db/backends/postgresql/base.py:98-104` and `369-383`; the call goes through `django/db/backends/postgresql/operations.py:192-193`.

**Evidence:** the pool runs `configure=self._configure_connection` in its worker threads. With `assume_role` set, `ensure_role()` calls `ops.compose_sql("SET ROLE %s", ...)`. That calls `mogrify(sql, params, self.connection)`, where `self.connection` is the Django wrapper, not the raw connection being configured. `mogrify` calls `wrapper.cursor()`, which calls `ensure_connection()`, `connect()` and then `pool.getconn()` from inside the worker that is supposed to be creating the connection.

A thread dump shows exactly this chain:

`_add_connection → _configure_connection → ensure_role → compose_sql → mogrify → cursor → ensure_connection → connect → get_new_connection → getconn → wait`

The method's own comment says it must not access anything on `self` beyond variables, and this breaks that rule.

**Impact:** every request fails with `OperationalError: couldn't get a connection after N sec` (30 seconds by default). If the wrapper already held a connection, `cursor()` from a worker thread would instead fail thread-sharing validation. The two features cannot be used together.

**Direction:** compose the `SET ROLE` statement using the raw `connection` argument, without going through the Django wrapper.

## [P2] The new `ensure_connection()` guard permanently breaks wrappers with `AUTOCOMMIT=False`, on every backend

**Where:** `django/db/backends/base/base.py:274-277`.

**Evidence:** with autocommit off, `atomic()` sets `commit_on_exit = False`. If the connection is closed inside the block, the outermost `Atomic.__exit__` takes the branch that sets `connection.connection = None` but leaves `in_atomic_block = True` (`django/db/transaction.py`). `closed_in_transaction` also stays `True`.

Before this change, the next query called `connect()`, which reset both flags. The new guard now raises before `connect()` is reached. `close()` returns early because `closed_in_transaction` is set, so nothing can clear the state.

SQLite, `AUTOCOMMIT=False`, `connection.close()` inside `atomic()`, then two later attempts, each preceded by `close()`:

- `main`: both queries succeed.
- `review-head`: both raise `ProgrammingError: Cannot open a new connection in an atomic block.`

**Impact:** the thread's connection is unusable after the block has already exited, typically until the process or thread is restarted. This affects users who never enable pooling.

**Direction:** reset `in_atomic_block` and `closed_in_transaction` on that exit path, or otherwise limit the guard to the time an `atomic` block is really active.

## [P2] Pools outlive `connections.close_all()` and are inherited, broken, by forked processes

**Where:** `django/db/backends/postgresql/base.py:200`, `243-246` and `385-397`.

**Evidence:** `_close()` only calls `putconn()`. The pool stays in the class-level dict with open sockets. `close_pool()` is not reached by `close()` or `close_all()`.

In a reproduction, I opened a pool, called `connections.close_all()` and then forked:

- The pool was still registered and open.
- The child had no pool worker threads.
- The child's first two checkouts received the parent's pre-fork connection objects.
- The third checkout timed out with `PoolTimeout`, although `max_size` was 4.

**Impact:** this applies to opted-in projects that query before forking, such as preloading application servers or `multiprocessing`. Closing all connections before the fork, which is enough without a pool, now leaves parent and child sharing PostgreSQL sockets. That risks protocol corruption, and the child's pool cannot grow.

**Direction:** provide and use a way to dispose of pools before forking, or key pools by process so a child builds its own.

## [P3] The documentation says `pool` is ignored with psycopg2, but it raises

**Where:** `docs/ref/databases.txt:270-271`; `django/db/backends/postgresql/base.py:290-292`.

**Evidence:** `get_connection_params()` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` whenever `pool` is truthy under psycopg2. The new test `test_connect_pool_setting_ignored_for_psycopg2` asserts that it raises, despite its name.

**Impact:** a user who follows the docs and shares settings between psycopg2 and psycopg 3 environments gets a failure on every connection under psycopg2.

## [P3] psycopg_pool older than 3.2 fails with an unclear error

**Where:** `django/db/backends/postgresql/base.py:217-234`; `docs/ref/databases.txt:270-271`.

**Evidence:** the constructor is always passed `check=`, and with health checks on the code reads `ConnectionPool.check_connection`. Both were added in psycopg_pool 3.2.0, which is why `tests/requirements/postgres.txt` pins `>=3.2.0`. The docs state no minimum and the import has no version check. This rests on the library's version history; I did not run an older release.

**Impact:** an environment with psycopg_pool 3.1 gets a `TypeError` or `AttributeError` on its first connection, instead of an `ImproperlyConfigured` that names the required version.
