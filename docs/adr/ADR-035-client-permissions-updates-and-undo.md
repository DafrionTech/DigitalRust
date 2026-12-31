# ADR-035: What a server tells its clients: permissions, live updates and undoable deletes

- **ID:** ADR-035
- **Date:** 2026-12-31
- **Last reviewed revision:** `2b8a2b1` (PR #233)
- **Owner/approver:** maintainer (approved 2026-12-31)
- **Decision status:** Adopted
- **Implementation status:** Implemented, not verified by a product; see Acceptance
- **Requirement:** Dionysus 2.1, 2.2, 4.1 and 4.2; DUK-06, DUK-08; Aphrodites 2.7, 2.9, 2.13; ADR-034 owner decision 2; #36, #49 (discovery), #234
- **Related:** ADR-004 (events), ADR-005 (delivery between machines), ADR-006 (access), ADR-014 and ADR-019 (Rune client), ADR-034 (undo)

## Problem and constraints

A Dionysus client learns three things too late or not at all.

1. **What the person may do.** The access filter answers one call at a time. On a restricted server
   an Editor is offered no change until a change was once allowed (DUK-06 fails).
2. **What others changed.** Events travel between machines (`POST /events`), not to clients. Over
   HTTP the client reads its view again every 5 s, and Filmology publishes nothing.
3. **That a delete can be taken back.** ADR-034 decided how undo behaves. No operation marks, brings
   back or erases.

DUK §10 says not to invent wire formats and leaves the permission answer open. Existing wire
contracts, the portable core without a runtime, and Rust 1.85 for the core stay as they are.

## Options considered

**Permissions**

1. More fields in `GET /components`. Rejected: that listing is the same for everyone and says what is
   installed; what one caller may do is another question and must not be cached with it.
2. An `allowed` list in every answer. Rejected: the client needs it before its first change.
3. A permission per entity. Deferred: the access filter knows none (Dionysus open decision 3).
4. **One route that asks the access filter for the caller (chosen).**

**Live updates**

1. WebSocket. Rejected: two directions where one is needed, and a new protocol crate on both sides.
2. Longer polling. Rejected: it keeps the delay and the load of today.
3. **Server-Sent Events, each carrying a CloudEvent (chosen).** SSE is plain HTTP and a WHATWG
   standard; axum already has it. The CloudEvent form is the one Aphrodites 2.9 names and
   `digitalrust-codecs` already writes. No new format.

**Deletes**

1. A `deleted_at` column on every table, and a filter in every read. Rejected: each read, list, find
   and rule would have to remember the filter, every existing table would need a migration, and there
   are none yet (ADR-008).
2. The client waits 5 seconds and deletes then. Rejected in ADR-034.
3. **The store sets the deleted entities aside, whole, with their links and the time (chosen).** They
   leave the live data in the same transaction, so no read can show them by mistake, and one new
   table holds them.

## Decision

### Permissions

`GET /components/{component}/permissions` answers for the caller its credential proves:

```json
{"component": "filmology", "unrestricted": false, "operations": ["list_movie", "read_movie"]}
```

- `operations` are the public operations this caller may perform now, by the same filter that decides
  each call. Everything not listed is forbidden. On an unrestricted component all are listed.
- An unknown token is refused with 403, a component that is not installed with 404. The answer is not
  cached.
- The client asks when it starts, when its stream opens, and when the server says that permissions
  changed. A server without the route leaves the client as it is today:
  what is unknown is not offered. The server still checks every call.

### Live updates

`GET /components/{component}/events` is a `text/event-stream`. Each message is one CloudEvent, with its
type as the SSE `event` and its identifier as the SSE `id`:

| Type | Data | Meaning |
|---|---|---|
| `entity_changed` | `id`, `type`, `change` (`created`, `updated`, `deleted`) | Read it again from its owner |
| `permissions_changed` | none | Ask for the permissions again |

- **The framework finds the changes, not the application.** After a commit the dispatcher compares the
  graph before and after. Both ends of a changed link count as changed, and so does an entity that
  shows a changed value by a value reference. So every generated application has live updates, for
  every type.
- **Nobody learns more than they may read.** A caller gets a change only if it may perform an operation
  that returns entities of that type. The event carries no value of the entity. A caller that may do
  nothing gets no stream (403).
- **Only committed changes** are told (2.7). They are not in the outbox: they are for whoever is
  connected, and are gone with the connection.
- **No history.** After each connection the client asks for its permissions and reads its view again,
  which covers whatever it missed. A client that falls behind is disconnected, which has the same effect.
- A comment every 15 s shows that the line is alive. The host sets how many streams it holds; one more
  is answered 503. Replacing or removing the component ends its streams, and so does
  `ComponentManager::end_watches`, which the host calls at shutdown.
- Business events (`Work::publish`) do not reach clients. They carry data, and no rule says who may
  read it. That needs a decision of its own.
- `GET /components/{component}/asyncapi.json` describes the stream.

A client that has a stream does not poll. One without, because the server is older or the line is
down, polls as before.

### Undoable deletes

`Controller::undoable_delete(type)` switches one type over. Without it nothing changes.

- `delete_<type>` keeps its name, input and answer. It checks what it checks today, then sets the entity
  and the children it owns aside, with their links and the time.
- `undelete_<type>` with `id` brings all of it back, with the same identifiers. It is a public
  operation with its own permission (G5). It is refused, and changes nothing, when the entity's
  required ends or multiplicities no longer hold, for example when its director was deleted too.
  A link whose other end was erased meanwhile is left out; one whose other end is itself set aside
  waits there and returns with it.
- Rules do not treat an entity that comes back as newly created, so its values are what they were.
- After 30 days (`KEEP_DELETED`) `Dispatcher::erase_deleted` erases it for good and returns what it
  erased, so the host can delete files. `digitalrust_host::upkeep::erase_every` runs it on a timer.

A client offers Undo when the permission answer lists `undelete_<type>`, and asks before deleting when
it does not.

### The client

- **Command palette** on ⌘K and Ctrl K in every described client: the lists, New for each type, the
  actions of the entity on screen, the model diagram, Settings and Back, each only when permitted. A
  button in the top bar opens it too and shows the keys.
- **Delete and Remove** act at once with a 5 s Undo where the server can undo, and name what went with
  the entity (Dionysus 2.8). Otherwise the question stays.
- **One read for many changes.** The view on screen is read again when an entity it shows changed, once,
  after any read of it that is on its way. A form keeps what was typed, and a refusal stays until the
  person does something about it.

## Consequences, risks, compatibility

- Additive on the wire: three routes, one operation per switched type. No existing route, body or
  status changes. An older client ignores all of it; a newer client works with an older server.
- **What changes on a switched type:** a delete no longer erases at once. Whoever must erase personal
  data at once needs an erase operation, which this does not add.
- A store that rebuilds a graph from its own tables must also keep what was set aside
  (`Graph::with_deleted`, `Graph::deleted`), or an undo finds nothing. `MemoryStore` and the SQLite
  `GraphStore` do; the latter gains the table `digitalrust_deleted`, which its `bootstrap` creates.
- The Filmology reference names no such operations, so its dispatcher stays as it is.
  `filmology_app::undoable_dispatcher` is the same application with its deletes switched over; the Rune
  client's window runs it.
- The comparison after each commit looks at every entity, like the copy each request already makes.
- `digitalrust-axum` names `futures-core` and the `sync` feature of `tokio`, both already in its graph
  through axum. No crate is added to any lockfile.
- Generated applications: Dafrion's cartridges have to call `undoable_delete` before a generated server
  can undo. Permissions and live updates need only the new host routes.

## Owner decisions

Both approved 2026-12-31.

1. The three contracts above: route and shape of the permission answer, SSE with CloudEvents, and
   `delete_<type>` that sets aside with `undelete_<type>` that brings back.
2. The client's own palette and Undo (ADR-034 decision 2): built here, because the owner asked for the
   server side for that purpose on 2026-12-31.

## Acceptance and evidence

Local, on Linux, with revision `2b8a2b1` as the base. "Shown" is a passing test.

| What | Evidence |
|---|---|
| A delete sets aside and an undo brings back the same identifiers, values, children and links; refused undos change nothing; erased after 30 days | `digitalrust-conformance/tests/undo.rs`; the same across a restart on SQLite: `adapters/seaorm-sqlite/tests/graph_store.rs` |
| Changes are told only after a commit, only of what changed, with value references and both ends of links | `undo.rs` |
| A caller gets the permission answer and the changes that are its own; unknown token, unknown component, too many streams, a component replaced while a client listens; the stream's description | `digitalrust-client-http/tests/updates.rs`, over a TCP connection on one machine |
| Erasing on a timer | `digitalrust-host/tests/upkeep.rs` |
| The client: permissions before a first call and when they change; one read for a burst; Undo by button and keys, after a failure too; the palette's commands; back to looking by itself without a stream | `clients/dionysus-ui-rune/src/tests/told.rs` |
| The same over HTTP on a described application, with two windows | `removed_and_deleted_entities_come_back_over_http` in `src/described_tests.rs` |
| Screens | `evidence/work-undo.png`, `evidence/palette.png` |

Not verified: a generated Dafrion application, a browser or another client reading the stream, a proxy
between client and server, many clients at once, a large graph, macOS and Windows, a screen reader.
No conformance step is judged again by this change.

## Change history

- 2026-12-31: Proposed, with its implementation in the server crates, the HTTP client and the Rune client.
- 2026-12-31: Owner approved the ADR. Decision status Adopted; implementation status unchanged.
