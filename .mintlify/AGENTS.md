# Writing for fitness app developers

Write for someone building a custom fitness app with Athletic Standard. Give each guide a concrete result the reader can see in their own app, such as the last workout's duration or a benchmark result compared with its prediction.

## Before drafting a page

- Read the [existing ATH guides](https://ath.fit/docs) and their [Markdown index](https://ath.fit/llms.txt). The [full text](https://ath.fit/llms-full.txt) is available for comparing coverage. Link to the relevant live guide for installation, imports, CLI commands and record history. Keep published URLs working.
- Check the release that a reader can install. Match the example code, package version and demo file to the same release. If a feature is only on the development branch, label it as unreleased.
- Trace each public API to its implementation and a working example or test. The Node examples are in `packages/npm/examples/`, native examples in `mobile/`, and the hosted app example in `examples/host-starter/`. Use the synthetic record in `examples/demo-athlete/` for reproducible output.

The live website and its Markdown index are built in [athleticstandard/website](https://github.com/athleticstandard/website). When a guide gets a published URL or a release changes the supported features, check the entry in `ath.fit/llms.txt`. Update the shared page data or `renderDocsIndex` in `src/lib/docsMarkdown.ts` there. If the website repository is unavailable, include the intended index change in the docs PR so its maintainer can apply it.

## Explain how a feature works

- For the first pass, map the released functionality to the things a builder wants to do in an app. Compare that map with the existing guides. Use public issues and discussions, when available, to find questions developers actually asked. Put the coverage gaps and the source paths you checked in the PR description.
- Follow one example from input to screen. Introduce each ATH term when the reader first needs it. Show what the call takes, the returned fields the app uses, what ATH stores or changes, and what the app must calculate or render itself.
- Explain choices using a case where choosing differently would change the app. For example, use the demo record to show why a workout card can say 23 minutes while the Fran benchmark within that session says 5:00. Identify the record and fields behind each number.
- Start from the same prerequisites as a new developer, run the published example in order, and compare the output with the guide. Where a reader is likely to get stuck, show a real empty result or error and the next step that resolves it. Keep exhaustive field lists in the reference.

## Guides and updates

Start the builder quickstart with a small app that reads a workout and displays its duration. Show the install command, code and expected output. Introduce mobile bindings or a hosted connection where the reader needs that choice. State which calls run on the device or server and whose permission they require.

For maintenance, follow merged changes to public APIs, package exports, supported versions, permissions and example code. Revise the affected guide and open a pull request for review. Run the examples you change, then run `mint validate` and `mint broken-links`. In the PR, identify the release or commit you tested and summarize anything you could not verify.
