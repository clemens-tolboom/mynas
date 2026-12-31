# Swift

Use this guide when writing, reviewing or testing Swift code. Follow the
project's existing architecture, naming conventions and build workflow.

## Before editing

- Check the Swift language mode, supported platforms and minimum deployment
  targets. The installed compiler may support features the project cannot use.
- Find the relevant target and its tests. Check how the project includes new
  source files and resources in the build.

## APIs and data

- Read calls aloud at the use site. Use argument labels to clarify meaning
  and units. Keep access as narrow as callers allow.
- Prefer immutable values and structs for data. Use classes when shared
  identity matters and actors when shared mutable state needs isolation.
- Model mutually exclusive states with an enum. Use associated values for
  data that only makes sense in a particular state.
- Introduce protocols or generics when callers need interchangeable behavior
  or a type relationship that a concrete API cannot express clearly.

## Errors and lifetimes

- Use an optional for an expected absence. Throw when callers need to know
  why an operation failed. Preserve the underlying error when adding context.
- Use `try?` only when every failure can be treated as absence. Reserve
  forced unwraps and casts for invariants that are clear at the call site.
- Check ownership when an object stores a closure that captures it. Decide
  who ends long-lived tasks, subscriptions and observation. Use `defer` for
  cleanup tied to a scope.

## Concurrency

- Keep UI state on the main actor. An `async` function can still perform
  blocking work on its caller's actor. Check where expensive work runs.
- Prefer structured concurrency when child work should end with its parent.
  For independent tasks, define who owns the result and handles cancellation.
- Recheck assumptions after `await`. If requests can overlap, decide which
  result may update state and test completion in reverse order.
- Address isolation and ownership when the compiler reports a data race.
  Document any synchronization guarantee the compiler cannot verify.

## SwiftUI and accessibility

- Give each piece of mutable state one owner. Derive values when possible
  and pass a binding only when a child needs to edit the owner's value.
- Keep view identity stable across updates. Use persistent model identifiers
  for collections that can be reordered, inserted into or filtered.
- Keep side effects out of `body`. Choose a task or event handler whose
  lifetime matches the work. Account for views appearing more than once.
- Prefer native controls. Check accessible names, keyboard navigation,
  focus and selection independently. Verify what happens during loading,
  after errors and when the user repeats an action.

## Verification

- Use the project's configured formatter, linter and test commands. For a
  Swift package, `swift build` and `swift test` are useful defaults. For an
  Xcode project, use its shared scheme and a supported destination.
- Test observable behavior. Keep unit tests deterministic and isolate
  external services, user data and persistent state in integration tests.
- For UI regressions, reproduce the interaction and assert the visible
  outcome. Locate controls by stable identifiers or measured bounds.
  Wait for a specific condition with a timeout. Avoid fixed click positions
  and timing assumptions.
- Verify affected targets on supported platforms where available. Report
  which checks ran and any platform or device coverage still missing.
