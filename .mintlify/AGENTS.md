# Writing for fitness app developers

Write for someone building a custom fitness app with Athletic Standard. Give each guide a concrete result the reader can see in their own app, such as the last workout's duration or a benchmark result compared with its prediction.

## Before drafting a page

- Read the [existing ATH guides](https://ath.fit/docs) and their [Markdown index](https://ath.fit/llms.txt). The [full text](https://ath.fit/llms-full.txt) is available for comparing coverage. Link to the relevant live guide for installation, imports, CLI commands and record history. Keep published URLs working.
- Check the release that a reader can install. Match the example code, package version and demo file to the same release. If a feature is only on the development branch, label it as unreleased.
- Trace each public API to its implementation and a working example or test. The Node examples are in `packages/npm/examples/`, native examples in `mobile/`, and the hosted app example in `examples/host-starter/`. Use the synthetic record in `examples/demo-athlete/` for reproducible output.

## Guides and updates

Start the builder quickstart with a small app that reads a workout and displays its duration. Show the install command, code and expected output. Introduce mobile bindings or a hosted connection where the reader needs that choice. State which calls run on the device or server and whose permission they require.

For maintenance, follow merged changes to public APIs, package exports, supported versions, permissions and example code. Revise the affected guide and open a pull request for review. Run the examples you change, then run `mint validate` and `mint broken-links`. In the PR, identify the release or commit you tested and summarize anything you could not verify.
