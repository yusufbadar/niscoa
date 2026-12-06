# React Bits (vendored)

Source: https://github.com/DavidHDev/react-bits (https://reactbits.dev), by David Haz.

Components taken, JavaScript and CSS variant, one folder each:

| Folder | Component | Where it came from |
| --- | --- | --- |
| `ShapeWaves/` | ShapeWaves | Supplied by the Niscoa owner. Same as `src/content/Backgrounds/ShapeWaves` apart from one trailing newline. Used in the landing page footer. |
| `Threads/` | Threads | Supplied by the Niscoa owner on 2026-12-06. Same as `src/content/Backgrounds/Threads` (last changed upstream 2026-10-09) apart from one trailing newline in each file. Wrapped by `src/landing/islands/threads.tsx`. |
| `FluxLines/` | FluxLines | Supplied by the Niscoa owner on 2026-12-06. Same as `src/content/Backgrounds/FluxLines` (last changed upstream 2026-11-14) apart from one trailing newline in each file. Wrapped by `src/landing/islands/flux-lines.tsx`. |

LetterGlitch, Dither and TechText were vendored for earlier versions of the
landing page and removed in version 3, when the page stopped using them. Threads
was removed then too and was vendored again on 2026-12-06.

## Provenance

Upstream commit that last changed each component, checked 2026-12-06 against
repository HEAD `5427a690fb5f489113f83cbfbde0f29e7f345e0c` (its `LICENSE.md` is
identical to ours):

| Component | Upstream commit |
| --- | --- |
| ShapeWaves | `4080d049533e9604b462d4f981451ee0c3c07a2f` |
| Threads | `619e45f04dbdfa36fe848c886b9ae5a79170a96e` |
| FluxLines | `c11eb578ae1c50f0cc04116554a4f23d58ccb24f` |

SHA-256 of each vendored file. Check with `shasum -a 256` before and after any update.

| File | SHA-256 |
| --- | --- |
| `LICENSE.md` | `4bdd1fa59a6b7d5954bc3b213dbc34e455c635a94bbcecf9293553797d0fad02` |
| `ShapeWaves/ShapeWaves.jsx` | `57565f1eb1ddb63369be6b436f2eb7131482d6343d151527f72974ace3546ee7` |
| `ShapeWaves/ShapeWaves.css` | `cef5656adade83f4d9bf2e4e10885a88139afdf5a4abe4a98fa667a428803bbf` |
| `ShapeWaves/ShapeWaves.d.ts` | `b6c884f0f296bd6f091815c36f1d1bd0ba94cf138b65430ea5f73c780126aaf6` |
| `Threads/Threads.jsx` | `90176900776bbd02660248eb9095811d4dc9ce6c8a9ab54dfac5701d74a2ed44` |
| `Threads/Threads.css` | `6541550c905e39ff1dc856d85e4783f8b5ab6dfa73c5bf63b58618379bbf5229` |
| `Threads/Threads.d.ts` | `f0678aaa17d5c5a23bd3fcd0151ba66a3372c7d2553e5e0b1adb5d73375ea215` |
| `FluxLines/FluxLines.jsx` | `a21d68152869612ea9c6b68590677e73fa685b90d2c99e17ad0480e88a675d70` |
| `FluxLines/FluxLines.css` | `c7cd45b33a69aa875e949ecd1b8fef8ba7ca8fe38f7e93a1aa95ea38b9291001` |
| `FluxLines/FluxLines.d.ts` | `c70d72ddf21a212ce578f62db0ab4c57a419608a1dc5b4e6c8c178ae21c485de` |

## Licence

These files keep their own licence, "MIT + Commons Clause License Condition v1.0".
The full text is in `LICENSE.md` beside this file, copied unchanged from the
repository. The rest of Niscoa is Apache-2.0. These files are not.

The Commons Clause part allows using the components inside an application, website
or product, and forbids selling, sublicensing or redistributing the components
themselves, alone or in a bundle.

## Rules for this folder

- The `.jsx` and `.css` files stay exactly as published, so they can be updated by
  copying a newer version over them. Do not edit them. Wrap them instead (see
  `src/landing/islands/shape-waves.tsx`).
- Each component has a `.d.ts` beside it. It types the props from the component's own
  parameter list. Import without the extension, for example
  `import ShapeWaves from '../vendor/react-bits/ShapeWaves/ShapeWaves'`.
- Threads and FluxLines import only React. They need WebGL2.
- ShapeWaves imports `vgpu`. It is pinned to 0.3.1, the version the React Bits
  repository uses. vgpu 0.6.0 breaks it (a texture validation error at start).
