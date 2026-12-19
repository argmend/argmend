# Changelog

## [0.5.3](https://github.com/argmend/argmend/compare/v0.5.2...v0.5.3) (2026-12-19)


### Bug Fixes

* accept parameters on a contentMediaType ([#345](https://github.com/argmend/argmend/issues/345)) ([17ed7b1](https://github.com/argmend/argmend/commit/17ed7b19c2bbb18ab65aeb516ac2b4a5b4ab87b3)), refs [#328](https://github.com/argmend/argmend/issues/328)
* quote a string phrase up to the next schema key ([#344](https://github.com/argmend/argmend/issues/344)) ([22281ec](https://github.com/argmend/argmend/commit/22281ecb67055f72e81fe6d736b6972f4864cf7a)), refs [#321](https://github.com/argmend/argmend/issues/321) [#322](https://github.com/argmend/argmend/issues/322) [#323](https://github.com/argmend/argmend/issues/323) [#332](https://github.com/argmend/argmend/issues/332) [#333](https://github.com/argmend/argmend/issues/333)
* report unevaluable propertyNames on an unchanged object ([#347](https://github.com/argmend/argmend/issues/347)) ([7533f47](https://github.com/argmend/argmend/commit/7533f4734037c2c76e12cf881303f2d443fa29ff))

## [0.5.2](https://github.com/argmend/argmend/compare/v0.5.1...v0.5.2) (2026-12-19)


### Bug Fixes

* keep valid strings and schema siblings ([#319](https://github.com/argmend/argmend/issues/319)) ([6472893](https://github.com/argmend/argmend/commit/64728935ea7e493dd924c0327afc1c9e6393d52f))
* repair tool-call text, schema checks, and previews ([#317](https://github.com/argmend/argmend/issues/317)) ([e438ac0](https://github.com/argmend/argmend/commit/e438ac014324289890b5815069486a564ddd6c07))
* scan typed keys, JSON numbers, and unwrapped schemas ([#320](https://github.com/argmend/argmend/issues/320)) ([a9b6cfe](https://github.com/argmend/argmend/commit/a9b6cfea47ef3c0de280700d34f30f475720c0c6))

## [0.5.1](https://github.com/argmend/argmend/compare/v0.5.0...v0.5.1) (2026-12-18)


### Bug Fixes

* evaluate a propertyNames pattern ([#284](https://github.com/argmend/argmend/issues/284)) ([5189baa](https://github.com/argmend/argmend/commit/5189baabc3bfe13be057e43a3013782a350b476b))
* inline a local ref that only has annotations ([#281](https://github.com/argmend/argmend/issues/281)) ([458b744](https://github.com/argmend/argmend/commit/458b744519295626e229c78f9aa300fe11ec3798))
* keep a quoted greater-than inside an xml attribute ([#289](https://github.com/argmend/argmend/issues/289)) ([3171f26](https://github.com/argmend/argmend/commit/3171f26b2404c156320ce987ccb77fc7cdfd3c32))
* keep an unquoted label escape out of a path ([#285](https://github.com/argmend/argmend/issues/285)) ([c65f84b](https://github.com/argmend/argmend/commit/c65f84b2279a26208993762924d4094e327b0c25))
* keep path scans and schema checks on the same rules ([#287](https://github.com/argmend/argmend/issues/287)) ([80a3374](https://github.com/argmend/argmend/commit/80a3374d64c9e7a3e874f4f69dc492d2cd9d60ce))
* keep unquoted device paths and forward-slash UNC paths ([#286](https://github.com/argmend/argmend/issues/286)) ([ee4cc32](https://github.com/argmend/argmend/commit/ee4cc3279006962faaf1e1d77c95e807cdb5972f))
* match patternProperties before refusing a key ([#282](https://github.com/argmend/argmend/issues/282)) ([5a19be9](https://github.com/argmend/argmend/commit/5a19be98b4d803717d732ec6e7c6458e2a033935))
* reject an invalid string pattern ([#278](https://github.com/argmend/argmend/issues/278)) ([ccaafae](https://github.com/argmend/argmend/commit/ccaafae4c4a036b4452090bbacf4f0498d12a590))
* report a typed pattern miss inside applicators ([#280](https://github.com/argmend/argmend/issues/280)) ([9142997](https://github.com/argmend/argmend/commit/914299711b914757a2dbf554d540eac4734904d4))
* stop unbounded local ref expansion ([#288](https://github.com/argmend/argmend/issues/288)) ([9ca46bb](https://github.com/argmend/argmend/commit/9ca46bb64a7fb5bc9476072c97e5b49d70ef0ba7))

## [0.5.0](https://github.com/argmend/argmend/compare/v0.4.4...v0.5.0) (2026-12-05)


### Features

* repair Windows paths and schema gaps from the open issues ([#261](https://github.com/argmend/argmend/issues/261)) ([24739e4](https://github.com/argmend/argmend/commit/24739e4f3c265ec0a744be71a4b7005886e4aed0)), closes [#246](https://github.com/argmend/argmend/issues/246) [#247](https://github.com/argmend/argmend/issues/247) [#248](https://github.com/argmend/argmend/issues/248) [#249](https://github.com/argmend/argmend/issues/249) [#250](https://github.com/argmend/argmend/issues/250) [#251](https://github.com/argmend/argmend/issues/251) [#252](https://github.com/argmend/argmend/issues/252) [#253](https://github.com/argmend/argmend/issues/253) [#254](https://github.com/argmend/argmend/issues/254) [#255](https://github.com/argmend/argmend/issues/255) [#256](https://github.com/argmend/argmend/issues/256) [#257](https://github.com/argmend/argmend/issues/257) [#258](https://github.com/argmend/argmend/issues/258) [#259](https://github.com/argmend/argmend/issues/259) [#260](https://github.com/argmend/argmend/issues/260)


### Bug Fixes

* keep a UNC or root path after one JSON value ([#264](https://github.com/argmend/argmend/issues/264)) ([4a06921](https://github.com/argmend/argmend/commit/4a069216b9610705a6601baa12602160cfd970e5))
* keep path separators and a second JSON value ([#263](https://github.com/argmend/argmend/issues/263)) ([cc0d059](https://github.com/argmend/argmend/commit/cc0d05946d9cf5b2a32ca93fe6df4de92e2ba465))

## [0.4.4](https://github.com/argmend/argmend/compare/v0.4.3...v0.4.4) (2026-12-04)


### Bug Fixes

* keep a caret inside a quoted Windows path ([#244](https://github.com/argmend/argmend/issues/244)) ([8206bc7](https://github.com/argmend/argmend/commit/8206bc7cf785ba519d4678a798e1fb0f5c2136a1)), closes [#243](https://github.com/argmend/argmend/issues/243)

## [0.4.3](https://github.com/argmend/argmend/compare/v0.4.2...v0.4.3) (2026-12-03)


### Bug Fixes

* keep a caret inside an unquoted Windows path ([#237](https://github.com/argmend/argmend/issues/237)) ([ddea326](https://github.com/argmend/argmend/commit/ddea326e805f885888a07cb0e9a08c14ae935247))
* keep a preview and an xml name aligned with repair ([#242](https://github.com/argmend/argmend/issues/242)) ([0d26592](https://github.com/argmend/argmend/commit/0d2659291afa87e2110314071dba7f20a76b2f9d))

## [0.4.2](https://github.com/argmend/argmend/compare/v0.4.1...v0.4.2) (2026-11-21)


### Bug Fixes

* keep a brace in a Windows path and the next path ([#230](https://github.com/argmend/argmend/issues/230)) ([3c60584](https://github.com/argmend/argmend/commit/3c6058418b473162b8bb42ae72a9b2d864034b88)), closes [#228](https://github.com/argmend/argmend/issues/228) [#229](https://github.com/argmend/argmend/issues/229)
* keep a comma or semicolon inside an unquoted filename ([#232](https://github.com/argmend/argmend/issues/232)) ([7c1858b](https://github.com/argmend/argmend/commit/7c1858b1180094696e36adbb6c2eedbeb3bf5e48))
* keep comment marks inside single triple quotes ([#235](https://github.com/argmend/argmend/issues/235)) ([e19d271](https://github.com/argmend/argmend/commit/e19d271d91dda0ec9416fcd812f0dcfb3188b131))
* keep comment marks inside triple quotes ([#234](https://github.com/argmend/argmend/issues/234)) ([72693a6](https://github.com/argmend/argmend/commit/72693a6de5f92b5b0e3ec1c894df1575a18d2345))
* keep path text that repair passes were changing ([#233](https://github.com/argmend/argmend/issues/233)) ([c61a3f9](https://github.com/argmend/argmend/commit/c61a3f92ebc9118eb2263aac3e8211f71b49ab8e))

## [0.4.1](https://github.com/argmend/argmend/compare/v0.4.0...v0.4.1) (2026-11-20)


### Bug Fixes

* keep a closing bracket inside an unquoted Windows path ([#226](https://github.com/argmend/argmend/issues/226)) ([cd93206](https://github.com/argmend/argmend/commit/cd932061c1a368dac2818b54919b13cedf42989b))
* keep a hash inside an unquoted Windows path ([#227](https://github.com/argmend/argmend/issues/227)) ([0a3ef12](https://github.com/argmend/argmend/commit/0a3ef12984042a7ddb729e40fe11de5df1aad5e3))
* use the parameter schema when required sits beside it ([#223](https://github.com/argmend/argmend/issues/223)) ([c96842a](https://github.com/argmend/argmend/commit/c96842aa4c8ef7ff3de6aaa6db9e32759802bb4a)), closes [#220](https://github.com/argmend/argmend/issues/220)

## [0.4.0](https://github.com/argmend/argmend/compare/v0.3.0...v0.4.0) (2026-11-06)


### Features

* let normalize take repair options ([#214](https://github.com/argmend/argmend/issues/214)) ([ff705c3](https://github.com/argmend/argmend/commit/ff705c3084e6d7f00272b0f9f1b66af8fd4823e9)), closes [#211](https://github.com/argmend/argmend/issues/211)


### Bug Fixes

* compare large integers with a power-of-ten bound ([#218](https://github.com/argmend/argmend/issues/218)) ([22467ac](https://github.com/argmend/argmend/commit/22467acb05699ced3fec43a6d7e4be3f4694b42f))
* keep a JSON Schema when it also has parameters ([#213](https://github.com/argmend/argmend/issues/213)) ([ab11943](https://github.com/argmend/argmend/commit/ab119438bc5e71cac0e83d66996a000c64d7b5f7)), closes [#210](https://github.com/argmend/argmend/issues/210)
* keep schema documents, apostrophes, and padded repairs ([#216](https://github.com/argmend/argmend/issues/216)) ([4238e8f](https://github.com/argmend/argmend/commit/4238e8fa29c6595182aa8297f470eec8396778dc))
* reject bad integer bounds, previews, and path unicode ([#217](https://github.com/argmend/argmend/issues/217)) ([c0d85ab](https://github.com/argmend/argmend/commit/c0d85abd3fc32fa2756248e42d1b8eb398643f53))

## [0.3.0](https://github.com/argmend/argmend/compare/v0.2.8...v0.3.0) (2026-11-06)


### Features

* accept OpenAI, Anthropic, and MCP tool definitions ([#185](https://github.com/argmend/argmend/issues/185)) ([603760e](https://github.com/argmend/argmend/commit/603760ec58a26a4dfcac144789712ffc6a93289b)), closes [#166](https://github.com/argmend/argmend/issues/166) [#157](https://github.com/argmend/argmend/issues/157)
* extract one JSON value after leading prose ([#187](https://github.com/argmend/argmend/issues/187)) ([ec96450](https://github.com/argmend/argmend/commit/ec96450fcf62ba33a7c52f2d79f022adfccc47a0)), closes [#169](https://github.com/argmend/argmend/issues/169)
* let callers turn off path, alias, and truncation repairs ([#183](https://github.com/argmend/argmend/issues/183)) ([08600e0](https://github.com/argmend/argmend/commit/08600e08f92a43223fd12d4c3f82aa8b70091657))
* mark public results non_exhaustive ([#182](https://github.com/argmend/argmend/issues/182)) ([c57b53c](https://github.com/argmend/argmend/commit/c57b53cd4ac0ed9a6b4fc59e757dbfc8e1453ca1)), closes [#158](https://github.com/argmend/argmend/issues/158)
* parse one JSON string when the schema asks for a container ([#186](https://github.com/argmend/argmend/issues/186)) ([87c1da3](https://github.com/argmend/argmend/commit/87c1da3ae0c8fe2341101d12d2329fde74fd1829)), closes [#167](https://github.com/argmend/argmend/issues/167)
* point schema rewrites and refusals at a JSON pointer ([#184](https://github.com/argmend/argmend/issues/184)) ([a80c617](https://github.com/argmend/argmend/commit/a80c61707d114ddaad5dcc0b6c33c7d870209491))
* preview a tool-call argument that is still streaming ([#206](https://github.com/argmend/argmend/issues/206)) ([79c8396](https://github.com/argmend/argmend/commit/79c8396ea7478f9b1fd60e337ed62c766b8112a7)), closes [#171](https://github.com/argmend/argmend/issues/171)
* wrap one scalar into an array when asked ([#205](https://github.com/argmend/argmend/issues/205)) ([feadb47](https://github.com/argmend/argmend/commit/feadb47984bbd9caf0e859f6d2e99cec7a6fcac3)), closes [#170](https://github.com/argmend/argmend/issues/170)


### Bug Fixes

* apply if, not, and oneOf inside parameters ([#175](https://github.com/argmend/argmend/issues/175)) ([da3883c](https://github.com/argmend/argmend/commit/da3883c998e5ef037304cf15e71798d0145d5df7)), closes [#156](https://github.com/argmend/argmend/issues/156) [#159](https://github.com/argmend/argmend/issues/159)
* close a number once whitespace ends it ([#174](https://github.com/argmend/argmend/issues/174)) ([f0415d6](https://github.com/argmend/argmend/commit/f0415d63a3d328a5a32a351a4f3067738ce90700)), closes [#163](https://github.com/argmend/argmend/issues/163)
* do not apply then when if fails allOf ([#181](https://github.com/argmend/argmend/issues/181)) ([891790e](https://github.com/argmend/argmend/commit/891790eeb740d5137ce26c4c5d2138f9b33b1a8d)), closes [#176](https://github.com/argmend/argmend/issues/176)
* keep a JSON escape after a one-letter label ([#172](https://github.com/argmend/argmend/issues/172)) ([2be0176](https://github.com/argmend/argmend/commit/2be0176f21795a139573018571158da2279e0e2b))
* refuse a value nested more than 128 levels ([#177](https://github.com/argmend/argmend/issues/177)) ([32b1230](https://github.com/argmend/argmend/commit/32b123035387645d60d0faf626c9bcfabaed02c4)), closes [#160](https://github.com/argmend/argmend/issues/160)

## 0.2.8

- A quoted Windows path keeps `!`, `?`, `*`, `[`, and `]`.
- An unquoted Windows path keeps `!`, `?`, `*`, and `[`. `]` still ends an array.
- A lone-backslash drive path inside a sentence keeps its backslashes.
- A newline that is not on that path stays a newline.
- Public docs, community health files, and the security workflows.

## 0.2.7

Tagged as `v0.2.7`. Earlier releases are the `v0.2` git tags.
