# Third-party code

## localsend

The Rust core of [LocalSend](https://github.com/localsend/localsend), licensed under
[Apache-2.0](localsend/LICENSE).

- Source: `packages/core` from release `v1.19.1` (commit `e81861cbb444a423a86262b2731c917ba7ed2eaf`)
- Changes: none. The upstream tests are left out.

It is copied here because Cargo would otherwise download the whole Flutter SDK, which is a submodule of
the LocalSend repository. Do not edit these files. To update, copy the same folder from a newer release
and change the version above.
