# Changelog

## [0.4.0](https://github.com/cedricziel/assistant/compare/v0.3.5...v0.4.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* **web-ui:** return the standard error envelope from A2A routes

### Features

* **app:** center the chat composer and move Persona selection into it ([e7accf3](https://github.com/cedricziel/assistant/commit/e7accf3beb4f8fac22109a8ade7b47e60459b9f3))
* **app:** center the chat composer and move Persona selection into it ([5bb2129](https://github.com/cedricziel/assistant/commit/5bb2129a82d64fcf576dd2dcd40ea84d2b29286a))
* **app:** define the chat design system with bundled Geist ([c5f6042](https://github.com/cedricziel/assistant/commit/c5f6042e28b4d456eb6809c71e6bdc1943c35be5))
* **app:** define the chat design system with bundled Geist ([9f6e257](https://github.com/cedricziel/assistant/commit/9f6e257b0b56695719ef9cf938b1d98eafad20ef))
* **app:** unify chat history and account navigation ([3c9e989](https://github.com/cedricziel/assistant/commit/3c9e989df457dd7dec3d3c1a2af90afd534cefbf))
* **app:** unify chat history and account navigation ([8774c8b](https://github.com/cedricziel/assistant/commit/8774c8bc3f9a6c99fa33997ce60ea897cffe2c22))
* **core:** add per-tool MCP policy and the stricter-of-two rule ([c474539](https://github.com/cedricziel/assistant/commit/c474539a30073e497923e7fc15f32ceb1ec9ba4b))
* **core:** replay wrapped tool calls as the model wrote them ([2d2ecc2](https://github.com/cedricziel/assistant/commit/2d2ecc2a03ae59937c0139cf9753ebfb6f5772b6))
* **core:** replay wrapped tool calls as the model wrote them ([db13df3](https://github.com/cedricziel/assistant/commit/db13df3ac17973062f81bb13438a5502ea709818))
* **core:** return each tool's effective policy with effective integrations ([3cb1289](https://github.com/cedricziel/assistant/commit/3cb1289dab6a134e1c387feba8e952ad98e8b2be))
* **core:** store per-tool MCP policy and tool listings ([35f489f](https://github.com/cedricziel/assistant/commit/35f489ff0b7af47e58caa0e9899c1e26872103a5))
* **mcp-client:** store each subject's tool listing ([20599bf](https://github.com/cedricziel/assistant/commit/20599bf94a96d02a1750e175359d226d4d9bd1b9))
* **runtime:** give run-code the turn's tools ([ac91f9a](https://github.com/cedricziel/assistant/commit/ac91f9a248fcba5bcd5587b99080b0ec7730200c))
* **runtime:** give run-code the turn's tools ([0088040](https://github.com/cedricziel/assistant/commit/00880403a354d4e9cb8dcae4454e25c0a07bc4f1))
* **sandbox:** embed and extract the shell archive ([a2a83b8](https://github.com/cedricziel/assistant/commit/a2a83b81e902161d7cdaaef362f1dae889846de8))
* **sandbox:** embed and extract the shell archive ([26e8c60](https://github.com/cedricziel/assistant/commit/26e8c607b3333bc605828d954463e79914d0d3f2))
* **sandbox:** fetch and precompile the shell and its commands by digest ([76bf930](https://github.com/cedricziel/assistant/commit/76bf9303a15a84aac60b87690adc62798c471ed2))
* **sandbox:** fetch and precompile the shell and its commands by digest ([8b705d6](https://github.com/cedricziel/assistant/commit/8b705d61a33bd33ce63e270d7dd9230db3b43ee1))
* **sandbox:** print the licences of what the sandbox embeds ([937fb9f](https://github.com/cedricziel/assistant/commit/937fb9fcea1b568d932b2b57419cf549e12f2b76))
* **sandbox:** print the licences of what the sandbox embeds ([c154953](https://github.com/cedricziel/assistant/commit/c1549534cda878496841cd5dc7d2eff3bd6045c0))
* **sandbox:** run shell scripts through CodeSandbox ([1bc2423](https://github.com/cedricziel/assistant/commit/1bc2423ef82d8af0b4634fb968c5f54d91dc27ca))
* **sandbox:** run shell scripts through CodeSandbox ([c348cc8](https://github.com/cedricziel/assistant/commit/c348cc859cf5fd36a7b9c9a60e224b475057a4ce))
* **sandbox:** stop a shell run when its commands run out of memory ([390a472](https://github.com/cedricziel/assistant/commit/390a472d6155c025e5fcf529a5fee860dd332a57))
* **sandbox:** stop a shell run when its commands run out of memory ([a955c03](https://github.com/cedricziel/assistant/commit/a955c03997c94521789473c29e4c09198b16ba58))
* **storage:** persist MCP tool policy and tool listings ([6548b96](https://github.com/cedricziel/assistant/commit/6548b96c5f5897f88b76723a1013b1fc1444581d))
* **tool-executor:** add a built-in browser tool ([721d41f](https://github.com/cedricziel/assistant/commit/721d41fc75d98f02c4e69f33af1730ea67eee310))
* **tool-executor:** add a built-in browser tool ([d7f079d](https://github.com/cedricziel/assistant/commit/d7f079d57d9de884d1cc57473119e1df622dcfb3))
* **tool-executor:** add MCP tool ranking and the searchable tool list ([3a6bc20](https://github.com/cedricziel/assistant/commit/3a6bc201062c24b7f645988f17b7bdc419c13769))
* **tool-executor:** rank MCP tools against keyword queries ([9525bab](https://github.com/cedricziel/assistant/commit/9525babdbd8291eecd8e942fa14a7c18edbfaf38))
* **tool-executor:** render the list of searchable MCP tools ([90bb474](https://github.com/cedricziel/assistant/commit/90bb4740113bb17b978ab3ccbac648c0436b9a91))
* **web:** show startup status until the first Flutter frame ([4a6b4b9](https://github.com/cedricziel/assistant/commit/4a6b4b93dd77071cff5411920625ea3be3385931))
* **web:** show startup status until the first Flutter frame ([c953fd1](https://github.com/cedricziel/assistant/commit/c953fd15f7daea3fcb8a8762c4570453c504adf4))


### Bug Fixes

* **app:** align secondary screens and keep forms usable with the keyboard open ([fdf4c49](https://github.com/cedricziel/assistant/commit/fdf4c49013655f3f44bead328505039660ccf1cf))
* **app:** align secondary screens and keep forms usable with the keyboard open ([95412b2](https://github.com/cedricziel/assistant/commit/95412b273afda70c87a237983306611a2f0d39ec))
* **app:** follow the shared layout breakpoint for Admin invitations ([20b01ef](https://github.com/cedricziel/assistant/commit/20b01efbbbb6d43912d1320f001b0f0c9b431c6b))
* **app:** make success chips readable in both themes ([658faba](https://github.com/cedricziel/assistant/commit/658faba8f9b35ac169af053769c55574b2aec53d))
* **app:** make success chips readable in both themes ([203ce24](https://github.com/cedricziel/assistant/commit/203ce2432d925e82a656b59f1049617723e78699))
* **app:** preserve automation steps and connections across editor layouts ([1b24019](https://github.com/cedricziel/assistant/commit/1b24019dc1fdb5ed3e473a2ae3c47daa0911265d))
* **app:** preserve automation steps and connections across editor layouts ([e73ebcd](https://github.com/cedricziel/assistant/commit/e73ebcd8852a55dcca257ac10b07caa191575571))
* **app:** re-arm approval cards when an open one is removed ([3899a96](https://github.com/cedricziel/assistant/commit/3899a966325869c55d4894e3c437e17a7219094b))
* **app:** restore Apple actions and preserve navigation on cancel ([9ee385c](https://github.com/cedricziel/assistant/commit/9ee385ca7a87d1260f445c398e0290d312021607))
* **app:** restore Apple actions and preserve navigation on cancel ([07f0b3e](https://github.com/cedricziel/assistant/commit/07f0b3e8fcb38511c709cb4457e59253bdf1715b))
* **app:** use adaptive confirmations after saves and chat errors ([77fb5be](https://github.com/cedricziel/assistant/commit/77fb5be354a14d10357975d21d35c478e4fed99d))
* **app:** use adaptive confirmations after saves and chat errors ([2c4049b](https://github.com/cedricziel/assistant/commit/2c4049b5b4f5df4a636911d97c441a229e008f33))
* **browser:** close gaps found in review ([dfbbfd9](https://github.com/cedricziel/assistant/commit/dfbbfd9d3a72742356b208a6d14ee750c9fb246f))
* **browser:** keep other pages from using an opened private address ([d1110af](https://github.com/cedricziel/assistant/commit/d1110af35f1508abfb01f41f4edc09b3aaf1ac21))
* **cli:** allow only a typed yes at a terminal, after it is quiet ([06e9108](https://github.com/cedricziel/assistant/commit/06e9108fd73d47e00155a599731cce5fb071df5b))
* **cli:** stop reading when an approval question is dropped ([a57070a](https://github.com/cedricziel/assistant/commit/a57070a39db01d76136acefafdb5e52ff2068857))
* **cli:** stop reading when an approval question is dropped ([6fae64a](https://github.com/cedricziel/assistant/commit/6fae64a1d4648775f92603bac6066661dd2deb76))
* **runtime:** deliver subagent progress and stop subagents with their turn ([54736b8](https://github.com/cedricziel/assistant/commit/54736b81ca2db838ad94985f3eeb5749184cc734))
* **runtime:** deliver subagent progress and stop subagents with their turn ([35be193](https://github.com/cedricziel/assistant/commit/35be193a36b2444bcf0aca3f8d311b7309d46233))
* **runtime:** keep a finished subagent's result when it is terminated ([77b75de](https://github.com/cedricziel/assistant/commit/77b75de0db8d04f3d32417a044a884125acae02a))
* stop stray input from answering an approval prompt ([37e8903](https://github.com/cedricziel/assistant/commit/37e890362df1618b3193fc022c676d1ca75e0517))
* **storage:** clear allowed tools when an integration's URL changes ([348e026](https://github.com/cedricziel/assistant/commit/348e0266598772ae6e33ef00e7b28ac6df1d0c32))
* **tool-executor:** check every connection of the browser, not only pages ([bf24b4f](https://github.com/cedricziel/assistant/commit/bf24b4fe5d674e6f7f6a843a00d478762da93a49))
* **tool-executor:** ignore filler words in tool searches ([af3b9c0](https://github.com/cedricziel/assistant/commit/af3b9c0aed653fd9000b8c4b682f54bf0d68c548))
* **tool-executor:** show the page after a screenshot too ([26816bf](https://github.com/cedricziel/assistant/commit/26816bf996db4a666442b7ede887a51f0a0f12ff))
* **web-ui:** keep hosted sign-in in Flutter on refresh ([fcd6f22](https://github.com/cedricziel/assistant/commit/fcd6f2274f0c6c6e60b6b0b23b3132e1649dcac2))
* **web-ui:** keep sign-in in Flutter and skip redundant OIDC prompts ([b25389e](https://github.com/cedricziel/assistant/commit/b25389e54ad8f944a574e6c9fd93d303a584200e))
* **web-ui:** skip email discovery for a sole OIDC organization ([59dfa3b](https://github.com/cedricziel/assistant/commit/59dfa3b5098d9f2b7804ec108cf9ad3d17721f54))


### Performance Improvements

* **sandbox:** compress the embedded archives with zstd ([c806bb6](https://github.com/cedricziel/assistant/commit/c806bb6ff5c94520a811ed009d8ee40218116947))
* **sandbox:** compress the embedded archives with zstd ([4d3fa33](https://github.com/cedricziel/assistant/commit/4d3fa33b0e87588e3d09ceeff31bd9f9870cb424))


### Code Refactoring

* **web-ui:** return the standard error envelope from A2A routes ([0158546](https://github.com/cedricziel/assistant/commit/01585468ae4558e2c0639734a5187caf2e66ed7f))

## [0.3.5](https://github.com/cedricziel/assistant/compare/v0.3.4...v0.3.5) (2027-01-02)


### Features

* **app:** add the code step to the workflow editor ([58ce64b](https://github.com/cedricziel/assistant/commit/58ce64bfb3968a5006404ef56e36bbdaaabb5bcb))
* **app:** add the code step to the workflow editor ([12303c3](https://github.com/cedricziel/assistant/commit/12303c3ec0bcc689fa71d5ef6643264308e7845a))
* **app:** add the Windows desktop app ([e531b2b](https://github.com/cedricziel/assistant/commit/e531b2bd689e0d216559d4824d45b11d804419f7))
* **app:** add the Windows desktop app ([46222c2](https://github.com/cedricziel/assistant/commit/46222c21af0b3c0e04a1ee25dba87f876a19331a))
* **app:** release a Windows installer with self-update ([4381fc0](https://github.com/cedricziel/assistant/commit/4381fc084d54c4fc1ba34c42057330ab31759957))
* **app:** release a Windows installer with self-update ([c30c5fa](https://github.com/cedricziel/assistant/commit/c30c5fae5bfa0eec6b74630c0aef9b75be130825))
* **app:** sign in through the default browser on Windows ([c593877](https://github.com/cedricziel/assistant/commit/c593877f59133a7a5caee91b67a69c7b8cc25701))
* **app:** sign in through the default browser on Windows ([dc47a8e](https://github.com/cedricziel/assistant/commit/dc47a8ec1556ad478d3e9a04a4b430cca5d1de04))
* **core:** configure the limits of sandboxed code ([e522bd1](https://github.com/cedricziel/assistant/commit/e522bd1302391ceba94f67bfd626fa46acccd9aa))
* **core:** configure the limits of sandboxed code ([e0e89b0](https://github.com/cedricziel/assistant/commit/e0e89b0546707e8a7a39c752019b1e636d4acb89))
* **core:** define the caller sandboxed code reaches tools through ([4b128e4](https://github.com/cedricziel/assistant/commit/4b128e43a870a24d4168c1e244b043f882bc4e63))
* **core:** define the caller sandboxed code reaches tools through ([3b21a51](https://github.com/cedricziel/assistant/commit/3b21a51a48d8233667b0a9a4f7bdc2bdad69e0d3))
* **core:** define the CodeSandbox seam and a scripted fake ([c0099d1](https://github.com/cedricziel/assistant/commit/c0099d108865b1b7bfd73f9511188a0307326551))
* **core:** define the CodeSandbox seam and a scripted fake ([aecbaa8](https://github.com/cedricziel/assistant/commit/aecbaa82fafa3c7f0b2c18a45a959e4c90f5ab85))
* **core:** parse and validate [sandbox.network] in org.toml ([f45ab0b](https://github.com/cedricziel/assistant/commit/f45ab0b887b5fa63e89fd7c3efcc38abf6eb022e))
* **core:** parse and validate sandbox network settings ([627c0a9](https://github.com/cedricziel/assistant/commit/627c0a9ce78d934300f6dc329b91e00da3dac5ec))
* **core:** switch the TLS backend from ring to aws-lc-rs ([9065346](https://github.com/cedricziel/assistant/commit/9065346859126347a79792479575977830eeb1f1))
* **core:** switch the TLS backend from ring to aws-lc-rs ([1ea96b1](https://github.com/cedricziel/assistant/commit/1ea96b1271b2474970e4b54bd7a08150b9d1531c))
* **runtime:** add the run-code tool ([b650f77](https://github.com/cedricziel/assistant/commit/b650f77bda4bd9bd75ed1ec65790806af5519a30))
* **runtime:** add the run-code tool ([064a3d6](https://github.com/cedricziel/assistant/commit/064a3d6efdb5dfe85ae266543c33d931bdb130ba))
* **runtime:** ask one nested approval at a time and cancel it with its call ([73c7d2f](https://github.com/cedricziel/assistant/commit/73c7d2f17a13e1072a3f9497b68ce06e96e59d73))
* **runtime:** ask one nested approval at a time and withdraw it with its call ([d4b7a49](https://github.com/cedricziel/assistant/commit/d4b7a49c88463390f1429a1aafb47bed8a70326c))
* **runtime:** let a running tool call tools behind the permission gate ([c904b0e](https://github.com/cedricziel/assistant/commit/c904b0e3b8408f5e11fcdc3fd0155e28f60d9719))
* **runtime:** let a running tool call tools behind the permission gate ([b5b45c8](https://github.com/cedricziel/assistant/commit/b5b45c814b94308b3735d02b1f28809e27ff5f2b))
* **runtime:** load large MCP tool sets on demand ([200746b](https://github.com/cedricziel/assistant/commit/200746b26036946b3520768c537ddde2df7cc7b0))
* **runtime:** load large MCP tool sets on demand ([2f58d33](https://github.com/cedricziel/assistant/commit/2f58d336fe251e26a325c36f04d2698ccbbe893c))
* **runtime:** record nested tool calls and give them the effects of direct ones ([b49458b](https://github.com/cedricziel/assistant/commit/b49458ba927e48ca8737faecf487a5025916a900))
* **runtime:** record nested tool calls and give them the effects of direct ones ([c4f49e9](https://github.com/cedricziel/assistant/commit/c4f49e9bf5f1be52841f03f0e92bbb909178e733))
* **sandbox:** add a hidden command that checks the code sandbox ([8a1509b](https://github.com/cedricziel/assistant/commit/8a1509b35fa640bea9385fba826b9c58e8787a03))
* **sandbox:** add a hidden command that checks the code sandbox ([462833c](https://github.com/cedricziel/assistant/commit/462833c422ea3cc0b0198efa26787f75f8a2bb34))
* **sandbox:** bound the tool requests and unfinished runs of code execution ([c24baa9](https://github.com/cedricziel/assistant/commit/c24baa90d132d377c5d1a3985760d5014908b962))
* **sandbox:** call the turn's tools from Python ([2a76baa](https://github.com/cedricziel/assistant/commit/2a76baae507b92168c7ba838d8583484b7a16dd0))
* **sandbox:** call the turn's tools from Python ([9479339](https://github.com/cedricziel/assistant/commit/9479339598c6cd6ee97d9f8557e135ca13d2b8ac))
* **sandbox:** cap running and unfinished runs ([dc0972b](https://github.com/cedricziel/assistant/commit/dc0972b7c70c805aab94af292ddac4740977636c))
* **sandbox:** cap running and unfinished runs ([f7b23ca](https://github.com/cedricziel/assistant/commit/f7b23ca765cb0f45562b95feb7ce153f6f3b1647))
* **sandbox:** embed the runtime and extract it into the install root ([83ba1f1](https://github.com/cedricziel/assistant/commit/83ba1f18947cb9b743db6218d550ccf1a9bf9846))
* **sandbox:** embed the runtime and extract it into the install root ([d419240](https://github.com/cedricziel/assistant/commit/d41924067382d880fd834dff3776fbe314020be9))
* **sandbox:** offer run-code on the server ([807bd46](https://github.com/cedricziel/assistant/commit/807bd4698a44f96ff9c8d6cea0cdfc03bab343fb))
* **sandbox:** offer run-code on the server ([fb1c782](https://github.com/cedricziel/assistant/commit/fb1c78226b431526b9aa6061d4c7b95ba35bcde3))
* **sandbox:** run Python behind the CodeSandbox trait ([4177e02](https://github.com/cedricziel/assistant/commit/4177e0282305dbdd5ca9c99340cf2f97b55be8e5))
* **sandbox:** run Python behind the CodeSandbox trait ([7862e7c](https://github.com/cedricziel/assistant/commit/7862e7c8603479e6f04397d3402d99dc76cdbbc7))
* **sandbox:** stop a run that makes too many tool requests ([bc644f3](https://github.com/cedricziel/assistant/commit/bc644f34e63e37a6f0a9ec246fd5b9b342f0147d))
* **sandbox:** stop a run's clock and free its slot while a person is awaited ([59bbdbe](https://github.com/cedricziel/assistant/commit/59bbdbe54e3ffc3aee0c24797b6640dfc639bcb2))
* **sandbox:** stop runs at their instruction, memory and time limits ([7285305](https://github.com/cedricziel/assistant/commit/7285305d673fc9af2accc3bf04f3369872326ee0))
* **sandbox:** stop runs at their instruction, memory and time limits ([cfbbf58](https://github.com/cedricziel/assistant/commit/cfbbf5830ab224a78064db12de2ce5bd65e76d46))
* **sandbox:** stop the clock and give up the run slot while a person is awaited ([44bc6b0](https://github.com/cedricziel/assistant/commit/44bc6b0c3dcd4a471e6a913d60fe20273f2dacb6))
* **storage:** accept and validate workflow code nodes ([9f37b53](https://github.com/cedricziel/assistant/commit/9f37b5342617e8c95d4253dcb519d0d8c8758398))
* **storage:** accept and validate workflow code nodes ([407c5e0](https://github.com/cedricziel/assistant/commit/407c5e03e9082c4f92e7b86ec8afe17461e29421))
* **storage:** journal the tool calls of sandboxed code runs ([6dc7d9a](https://github.com/cedricziel/assistant/commit/6dc7d9a2a67e310987d4599d874e4f3a7e2d1a0c))
* **storage:** journal the tool calls of sandboxed code runs ([b63ad65](https://github.com/cedricziel/assistant/commit/b63ad65688dc564893df4862ab4d56e889417143))
* **tool-executor:** batch file edits and reject ambiguous matches ([0fdba5d](https://github.com/cedricziel/assistant/commit/0fdba5d53b0bc3552b268546b6bf0add5cf72e7e))
* **tool-executor:** batch file edits and reject ambiguous matches ([06faaee](https://github.com/cedricziel/assistant/commit/06faaee7baba5a8e53c90a4f32237fc9589e9288))
* **tool-executor:** fetch several pages per web-fetch call ([9697812](https://github.com/cedricziel/assistant/commit/96978124c58cbe44612069020434dc6e3a43cc35))
* **tool-executor:** fetch several pages per web-fetch call ([469bbd1](https://github.com/cedricziel/assistant/commit/469bbd126495d1d8137a58b90e47adbd5ba708f1))
* **tool-executor:** let tools opt in to being called from code ([12ef3e0](https://github.com/cedricziel/assistant/commit/12ef3e02d90df9f746137b0fc5083efcd7747efa))
* **tool-executor:** let tools opt in to being called from code ([5ce80ff](https://github.com/cedricziel/assistant/commit/5ce80ff3b018bf46500a0601f33683b40213f015))
* **tool-executor:** merge the memory tools into one ([c5c58a9](https://github.com/cedricziel/assistant/commit/c5c58a9672892c2605afe89acdf8ca09649cdc24))
* **tool-executor:** merge the memory tools into one ([7f9e8b8](https://github.com/cedricziel/assistant/commit/7f9e8b8c80e7122a68711e1bef4268b757e96677))
* **tool-executor:** merge the scheduling tools into one ([87f49a5](https://github.com/cedricziel/assistant/commit/87f49a53a6d29238e77bc5f5584ece54cf9b207b))
* **tool-executor:** merge the scheduling tools into one ([630eabd](https://github.com/cedricziel/assistant/commit/630eabd6694fa00ff7c5794e6408065aff3a12bd))
* **tool-executor:** merge the skill tools into one ([c67707e](https://github.com/cedricziel/assistant/commit/c67707e62cc7cff6b9ca09bf7eed26e80b224394))
* **tool-executor:** merge the skill tools into one ([ef89146](https://github.com/cedricziel/assistant/commit/ef89146046db366c5cd838f1e886321f0b95b356))
* **tool-executor:** merge the subagent tools into one ([21c228f](https://github.com/cedricziel/assistant/commit/21c228f2f3322189c91f07f9cb2f2b7790ad86b0))
* **tool-executor:** merge the subagent tools into one ([39b2003](https://github.com/cedricziel/assistant/commit/39b20039060e2744d9e54b79ea8b4856d4c7cf54))
* **tool-executor:** page file-read by line ([9902242](https://github.com/cedricziel/assistant/commit/9902242e39f915e6f8796daa0792ed8ec32fdf10))
* **tool-executor:** page file-read by line ([69bde35](https://github.com/cedricziel/assistant/commit/69bde357b13ced9d3fefdcd4b450f88dd3c55821))
* **tool-executor:** search file contents with file-search ([27164ea](https://github.com/cedricziel/assistant/commit/27164ea64765fc4be2a1ad9fd3d61e0acf748639))
* **tool-executor:** search file contents with file-search ([adff62d](https://github.com/cedricziel/assistant/commit/adff62df511820ff8f65e7a96e5079651ed20605))
* **web-ui:** run workflow code steps in the process sandbox ([ee5937e](https://github.com/cedricziel/assistant/commit/ee5937e80864104fd7a29abc72f78b445bd4c387))
* **web-ui:** run workflow code steps in the process sandbox ([efb5e78](https://github.com/cedricziel/assistant/commit/efb5e78d001ef6ef99461b46ff59aebf7663e324))
* **workflow:** limit the hosts HTTP steps may reach ([7ba9a9b](https://github.com/cedricziel/assistant/commit/7ba9a9b31db7943a67b71bc358681a5edd081a7f))
* **workflow:** limit the hosts HTTP steps may reach ([654c0c8](https://github.com/cedricziel/assistant/commit/654c0c8366437d7ba208bf28fa34a81a35c7947a))
* **workflow:** pass completed step outputs to action executors ([36e6163](https://github.com/cedricziel/assistant/commit/36e6163c908a4c3e83ea884680ec75d470be2b2e))
* **workflow:** pass completed step outputs to action executors ([4a25fc1](https://github.com/cedricziel/assistant/commit/4a25fc17a0a602456a38133264c62f2375ad078f))
* **workflow:** run code steps in the sandbox ([d2c2c11](https://github.com/cedricziel/assistant/commit/d2c2c11be936f4ad8e7a6c17d27c799994389ccd))
* **workflow:** run code steps in the sandbox ([4c0098f](https://github.com/cedricziel/assistant/commit/4c0098feb009a09680d6236675f7470db11a3966))
* **workflow:** stop code steps that the org's rules do not allow ([16e7ec7](https://github.com/cedricziel/assistant/commit/16e7ec7c2bf1f7e7976ed6458bee9f0c349866ab))
* **workflow:** stop code steps that the org's rules do not allow ([35d5e77](https://github.com/cedricziel/assistant/commit/35d5e7767f491fc4de11d94c9107274230fbcbc1))


### Bug Fixes

* **a2ui:** keep data-model order when deleting an entry ([fa286c4](https://github.com/cedricziel/assistant/commit/fa286c4fa6499f576a26440425530175bf35a4e7))
* **api:** stop sending empty optional query parameters ([2f767b6](https://github.com/cedricziel/assistant/commit/2f767b6b6e333735584885f7602f025c97636e55))
* **app,cli:** show tags after a black flag that name no subdivision ([ae77191](https://github.com/cedricziel/assistant/commit/ae771912e25a0cea06cb059e792c017cd89b44b1))
* **app,cli:** write out characters an approval cannot show ([a3b4e6f](https://github.com/cedricziel/assistant/commit/a3b4e6f8728011071bad590bdc78d5bad9f63b68))
* **app,cli:** write out characters an approval cannot show ([1ed32ed](https://github.com/cedricziel/assistant/commit/1ed32ed8428199cc228376e48efcfa3947c2c495))
* **app,cli:** write out characters an approval cannot show ([e1b3c49](https://github.com/cedricziel/assistant/commit/e1b3c49fb131f3b6ab93dfe7ecffb056a36f40f9))
* **app:** do not read a signed-server check as proof of the entitlements ([08b2390](https://github.com/cedricziel/assistant/commit/08b23906d1949ff297db4473a6d986dd96501489))
* **app:** give a restored turn Stop, its queue and later approvals ([281a15c](https://github.com/cedricziel/assistant/commit/281a15c7ddb103aa4bebd306c78e263473f4b03a))
* **app:** give a restored turn Stop, its queue and later approvals ([112f416](https://github.com/cedricziel/assistant/commit/112f416c0ea9c8ee934164569824466e26f4d597))
* **app:** keep a waiting approval answerable after a refresh ([c041a79](https://github.com/cedricziel/assistant/commit/c041a793666232128f05e079b20c8e9c0198e5e6))
* **app:** keep a waiting approval answerable after a refresh ([bc92ac7](https://github.com/cedricziel/assistant/commit/bc92ac72aaa43dbc5104444e10f48b47efc07404))
* **app:** keep token spacing and MCP Apps in the live stream ([f305ccd](https://github.com/cedricziel/assistant/commit/f305ccdec43c3e8526e7a917b1f50324cc964c6c))
* **app:** keep token spacing and MCP Apps in the live stream ([077acec](https://github.com/cedricziel/assistant/commit/077aceca5e8d38102b8f9da8803baa286dec69d4))
* **app:** make macOS self-update replace the installed app ([1546b97](https://github.com/cedricziel/assistant/commit/1546b97f6abfdc33842da1d16f0b422d8d799e13))
* **app:** make macOS self-update replace the installed app ([a767002](https://github.com/cedricziel/assistant/commit/a767002fb1c1bb5fd7956d23c3af874a5b687334))
* **app:** make the approval card say what it does not show ([a9fc1c1](https://github.com/cedricziel/assistant/commit/a9fc1c1d81ea714ace84666125b845ad6a8567b3))
* **app:** make the approval card say what it does not show ([f7ff659](https://github.com/cedricziel/assistant/commit/f7ff6594d83ee74824cb0982adb8085af616df73))
* **app:** make the approval card say what it does not show ([cf3f0d1](https://github.com/cedricziel/assistant/commit/cf3f0d1fbda20e6a15729d005f1e7b25f40403a3))
* **app:** never cut an emoji in half when shortening text ([e54301b](https://github.com/cedricziel/assistant/commit/e54301b56a92ff582cabc4b06eeb8ee6ce0dd89e))
* **app:** never cut an emoji in half when shortening text ([1358168](https://github.com/cedricziel/assistant/commit/1358168bc8c22446fab4435de966af6f2b29586d))
* **app:** open onboarding for users without a persona ([e346b54](https://github.com/cedricziel/assistant/commit/e346b549dcb741cac43bdb49d0a315004eb8fe72))
* **app:** open onboarding for users without a persona ([22fe619](https://github.com/cedricziel/assistant/commit/22fe61948184e3d72488c89d76e01f886a63a917))
* **app:** pass the test suite on Windows ([c925b49](https://github.com/cedricziel/assistant/commit/c925b4975262768a31123aebfc46c4a9715e39e8))
* **app:** pass the test suite on Windows ([9989996](https://github.com/cedricziel/assistant/commit/9989996ce755425a53f04ff07bcfd2248a9bd38c))
* **app:** save exported text as UTF-8 ([5e0328b](https://github.com/cedricziel/assistant/commit/5e0328befb850df3b69882b59712ea0f47be76d6))
* **app:** save exported text as UTF-8 ([25d8e37](https://github.com/cedricziel/assistant/commit/25d8e3797165a4aba288b288e3a5a15dcac5e8f3))
* **app:** stream responses through fetch on the web ([99bbc99](https://github.com/cedricziel/assistant/commit/99bbc99d81e24cc0409bf3a5e9f59ef9af90ae26))
* **app:** stream responses through fetch on the web ([fd266b0](https://github.com/cedricziel/assistant/commit/fd266b0191ff51562d82046b9b9cf06ce59ca473))
* **app:** theme A2UI surfaces through material_ui ([b934fdf](https://github.com/cedricziel/assistant/commit/b934fdf09d42ef43f32a31ee563bc3f030875384))
* **app:** theme A2UI surfaces through material_ui ([3132d11](https://github.com/cedricziel/assistant/commit/3132d1152747f01ae4da0744a094c54e89a13ab6))
* **build:** enable serde_json preserve_order for the whole workspace ([5b4c1ce](https://github.com/cedricziel/assistant/commit/5b4c1ce35e6f230271ebb7914dafc11f7dff111e))
* **build:** make serde_json preserve_order explicit and safe ([38146e8](https://github.com/cedricziel/assistant/commit/38146e839eed0bca9aacf64963ff8926f3f34182))
* **ci:** stop merged pull requests from cancelling main's run ([90682a7](https://github.com/cedricziel/assistant/commit/90682a71872bd4f3d61968a7d808558b3d9787b4))
* **ci:** stop merged pull requests from cancelling main's run ([85930b1](https://github.com/cedricziel/assistant/commit/85930b1696f997046ecd9d60c85303d4dd24829e))
* **cli:** discard input typed before a question is printed ([d41ae7b](https://github.com/cedricziel/assistant/commit/d41ae7b856e676b37cae2d96a6653c4e15d0d46e))
* **core:** allow the deprecated rustls ring provider ([cd9aa7f](https://github.com/cedricziel/assistant/commit/cd9aa7f3cadf200f031723f9094e400f8581c09d))
* **core:** hold at most eight unfinished runs by default ([1c189ba](https://github.com/cedricziel/assistant/commit/1c189ba21afb80b9e1f42a834aa3328ceca63e19))
* **core:** hold at most six unfinished runs by default ([43b94de](https://github.com/cedricziel/assistant/commit/43b94decd72b67b04c48a9e452699c376b4bd8a7))
* **core:** match permission rules against key-sorted JSON ([ddfb4e7](https://github.com/cedricziel/assistant/commit/ddfb4e770a067a32419f3775a222454c340ab184))
* **core:** use safe offsets for daily notes and think tags ([78c84c9](https://github.com/cedricziel/assistant/commit/78c84c9b1cb67ab52e925390f39673fcd42ee9c4))
* cut long text between characters ([f5737c6](https://github.com/cedricziel/assistant/commit/f5737c6f2bdac504fe2b1762ff869338fc02b9f7))
* **deps:** clear the rustls deprecation and new advisories ([21b17ae](https://github.com/cedricziel/assistant/commit/21b17aeaed7dbc0755e59571d22ca108adea4471))
* **deps:** patch curve25519-dalek and record the eventsource-stream advisory ([6b8c867](https://github.com/cedricziel/assistant/commit/6b8c8676d276a84803eded4a858c54816148edad))
* **llm:** decode unicode escapes in the live reply preview ([7b14596](https://github.com/cedricziel/assistant/commit/7b145961d43e50489d60ef0a38d7a68ab1ac6fb0))
* **llm:** decode unicode escapes in the live reply preview ([8ae5182](https://github.com/cedricziel/assistant/commit/8ae51823a14e68bf830e96ffefaa295147819495))
* **runtime:** bound the attachments a run keeps from its nested calls ([5952540](https://github.com/cedricziel/assistant/commit/595254052c6d6f2f049e225de1734152f06b007b))
* **runtime:** bound the attachments a run keeps from its nested calls ([9ff64bd](https://github.com/cedricziel/assistant/commit/9ff64bd16547c2c7495598dc484b08b812260123))
* **runtime:** end nested calls with their run and limit them to offered tools ([0f49454](https://github.com/cedricziel/assistant/commit/0f49454ff39176f6e4878167fbfa217999c645bc))
* **runtime:** keep a Stop the database could not take ([e4c9d11](https://github.com/cedricziel/assistant/commit/e4c9d11f1e3871b1dae1fe50ed4e9f00b9ca59cb))
* **runtime:** keep an always answer's rule and free a closed prompt sooner ([ad63d73](https://github.com/cedricziel/assistant/commit/ad63d73c73146b85375ffd0f1c4d3186230fae08))
* **runtime:** keep approval prompts and saved rules bound to their calls ([ddb6dda](https://github.com/cedricziel/assistant/commit/ddb6ddaa69287e424dc2628cfa2244b4b133f7b7))
* **runtime:** keep hosted web tools callable from code ([c90a514](https://github.com/cedricziel/assistant/commit/c90a51422590125f3710ab6d6c4c48efb42f4c0b))
* **runtime:** keep multi-byte text when summarising long histories ([0a7f470](https://github.com/cedricziel/assistant/commit/0a7f4704e9ae1692ab1f7845e32e0bb0686aeb34))
* **runtime:** keep Stop working when the cancel cannot be recorded ([dab5198](https://github.com/cedricziel/assistant/commit/dab5198e60be50439a4f443bff25b5a34306d011))
* **runtime:** return a failed turn as an error ([dba34bd](https://github.com/cedricziel/assistant/commit/dba34bda68e4a09672024ead4fc39a72337cea10))
* **runtime:** return a failed turn as an error ([b060c33](https://github.com/cedricziel/assistant/commit/b060c334e6ad43d1e7db06f8d145a266687cdd94))
* **runtime:** run at most eight nested tools at once and stop counting withdrawn calls ([3baab5a](https://github.com/cedricziel/assistant/commit/3baab5aed4b835e51176523a3c290a511f3d8cf8))
* **runtime:** run the skill improvement task, and only with learning on ([7c5f7fa](https://github.com/cedricziel/assistant/commit/7c5f7fa373cc8f5a4015b4fd05bbb1f8b2afce15))
* **runtime:** run the skill improvement task, only with learning on ([5be92f8](https://github.com/cedricziel/assistant/commit/5be92f8564f087753bb17e30941699adf8e5dd85))
* **runtime:** stop a script from prompting its user without end ([a47d395](https://github.com/cedricziel/assistant/commit/a47d395b49c7274bb68d966fd83c42c250fcd911))
* **runtime:** stop a script from prompting its user without end ([c363a53](https://github.com/cedricziel/assistant/commit/c363a53975c5ecb7f06777df67578eda0766cb72))
* **runtime:** stop a tool call from hiding what an approval shows ([11a62db](https://github.com/cedricziel/assistant/commit/11a62db97d2b1307f4e5feea0b503d6aec1d1a5f))
* **runtime:** stop a tool call from hiding what an approval shows ([4def27f](https://github.com/cedricziel/assistant/commit/4def27f7131045bdc8557144332c102ae8f86b86))
* **runtime:** stop a turn another process runs ([b787695](https://github.com/cedricziel/assistant/commit/b787695e95e627098dee4d507021b0ebdc9bfee2))
* **runtime:** stop a turn another process runs ([7ad6605](https://github.com/cedricziel/assistant/commit/7ad6605ebb0fadcfffd090014b683fa17c058b3c))
* **runtime:** stop asking once a script gives up a question ([6c6ce59](https://github.com/cedricziel/assistant/commit/6c6ce59b9194bedbfb729f28663d7e0fc65abb4f))
* **runtime:** stop counting a dropped nested call as waiting at once ([cac4272](https://github.com/cedricziel/assistant/commit/cac427239302e231cb5d852897a9379e89878772))
* **runtime:** stop nested tool.result webhooks from holding the turn ([e0bfb15](https://github.com/cedricziel/assistant/commit/e0bfb157ecd93a7f41661bb2cb196a072b0fc3d1))
* **runtime:** stop nested tool.result webhooks from holding the turn ([ce68c60](https://github.com/cedricziel/assistant/commit/ce68c601fc9dd6f462bf9725203f6be3952034de))
* **runtime:** tell the model what run-code can write ([1ff4abb](https://github.com/cedricziel/assistant/commit/1ff4abb524314cb9bce17db1a5b7016fb1fc8626))
* **runtime:** track the loaded skill when part of the call fails ([5310f14](https://github.com/cedricziel/assistant/commit/5310f147983343932109bb95c2cb1b5bafcb35c7))
* **runtime:** track the loaded skill when part of the call fails ([c50ad7c](https://github.com/cedricziel/assistant/commit/c50ad7ccce698abf7df30bb755774c77014e5642))
* **sandbox:** allow at most 512 concurrent runs ([212f85f](https://github.com/cedricziel/assistant/commit/212f85ff2d8a043864e4e0b6c6db75809d400f47))
* **sandbox:** bound what a script takes from the server ([7c41194](https://github.com/cedricziel/assistant/commit/7c41194a7d3b36c4446463b572b98b4ab6f7e3d0))
* **sandbox:** bound what open and truncated files hold on the host ([6754562](https://github.com/cedricziel/assistant/commit/6754562263f7cdbb58ca2a144eb1adeb37c7768d))
* **sandbox:** bound what open files, calls and shrinking files hold ([3e2612b](https://github.com/cedricziel/assistant/commit/3e2612b107711d82de8a46364acb10bc4df19913))
* **sandbox:** bound what refused tool calls hold ([d91b47e](https://github.com/cedricziel/assistant/commit/d91b47ea3870f930a08a9446d01f1432bd250ec1))
* **sandbox:** charge work an approved call does while the clock is stopped ([0478848](https://github.com/cedricziel/assistant/commit/0478848b08c28de53a6c3634277fb85a226bef41))
* **sandbox:** close the gaps review found in the approval clock ([969e032](https://github.com/cedricziel/assistant/commit/969e03208dbdfa9d8fe00300f9c4ea244202fc5d))
* **sandbox:** count every tool request ([8416b7a](https://github.com/cedricziel/assistant/commit/8416b7ab39c072342db2b6fa149c4f56fe41d2c6))
* **sandbox:** drop the calls a script gives up on ([6d06c7f](https://github.com/cedricziel/assistant/commit/6d06c7f695dc3a92f2afa516525aeac877355286))
* **sandbox:** free a run's memory before its slot ([c3ee837](https://github.com/cedricziel/assistant/commit/c3ee8377e8c6a7b4de40a8bfeaac5a458b16fe0f))
* **sandbox:** give freed memory back before a run frees its slot ([c32f30e](https://github.com/cedricziel/assistant/commit/c32f30e7060ef3d690aaa180624d78704b952634))
* **sandbox:** give run memory back and close the remaining gaps in its bounds ([41c57c0](https://github.com/cedricziel/assistant/commit/41c57c06b099ad485529ca6bfa5c6818841702de))
* **sandbox:** inherit the workspace rust-version ([71370b2](https://github.com/cedricziel/assistant/commit/71370b26ce9731f7fcf77fce98f1a9024926fa75))
* **sandbox:** let other tasks run between the parsing of tool arguments ([6592a1f](https://github.com/cedricziel/assistant/commit/6592a1f8a2dfcaf4d093a3556ca691c54948ef43))
* **sandbox:** log a failing engine at warn ([48f1faf](https://github.com/cedricziel/assistant/commit/48f1faf34d9ae40028fbde244d4acd57f4181a5d))
* **sandbox:** run the library and the runtime on Wasmtime 51.0.2 ([afb9f9c](https://github.com/cedricziel/assistant/commit/afb9f9c36754075250e294d8c5665d32ac0b5180))
* **sandbox:** run the sandbox on Wasmtime 51.0.2 ([f5dad44](https://github.com/cedricziel/assistant/commit/f5dad444c91b1506b599c3d6a70861ed892b0625))
* **sandbox:** weigh objects and lists in the limit on argument values ([f3104e4](https://github.com/cedricziel/assistant/commit/f3104e4e4b4febe73c367f589cd42186d262951c))
* **sandbox:** yield every 10 ms while a run is busy ([ea3379c](https://github.com/cedricziel/assistant/commit/ea3379cbda9d28c7051e3eb89cbb806667d77532))
* **tool-executor:** cut long tool output between characters ([45bb063](https://github.com/cedricziel/assistant/commit/45bb063ff54bc02bd75414037b8c9bf39047378c))
* **tool-executor:** keep subagents within their parent's limits ([6675b5e](https://github.com/cedricziel/assistant/commit/6675b5e2803a3e079c975300a56ecaa33c5cd22e))
* **tool-executor:** keep subagents within their parent's limits ([125f7a1](https://github.com/cedricziel/assistant/commit/125f7a1b62e998d62959e049d5183c51ebd171ad))
* **tool-executor:** keep tool JSON independent of hash and server order ([61cb8d8](https://github.com/cedricziel/assistant/commit/61cb8d8c9e581b21895cbb32327e47c34c1f6374))
* **transcription:** send Whisper and Ollama uploads ([60bdd03](https://github.com/cedricziel/assistant/commit/60bdd03a94569e49f05068bf680eb1c4b15d675e))
* **transcription:** send Whisper and Ollama uploads ([9404bc5](https://github.com/cedricziel/assistant/commit/9404bc5be77a1f2bdefa9ae9cbca3acab2333922))
* **web-ui:** accept the stream token the web app sends ([0ce54df](https://github.com/cedricziel/assistant/commit/0ce54dff83569c179c7901f9433a6ee68ad396db))
* **web-ui:** remove an unused import from a test ([21da8f0](https://github.com/cedricziel/assistant/commit/21da8f0728ea02c7c4a1206f8fdfdf0e91af0358))
* **web-ui:** remove an unused import from a test ([7de4352](https://github.com/cedricziel/assistant/commit/7de43528162ed6b82b276cf66b9ed4f847bdb2d0))
* **web-ui:** remove an unused import from a test ([a83578d](https://github.com/cedricziel/assistant/commit/a83578d1a493c99a83d0965c513b8c286c46108f))
* **web-ui:** remove an unused import from a test ([465ce02](https://github.com/cedricziel/assistant/commit/465ce022bea59e742b16d7772a0caaf58fbce384))
* **web-ui:** replay tokens as text, like the live stream ([d775f09](https://github.com/cedricziel/assistant/commit/d775f0908e39973773f049439292f9142c5e51ed))
* **web-ui:** replay tokens as text, like the live stream ([65cfd29](https://github.com/cedricziel/assistant/commit/65cfd29f8d19dc5e354c1c78ba356f93b1679926))
* **web-ui:** report running and cancelled tool calls in the history ([59a72b3](https://github.com/cedricziel/assistant/commit/59a72b35ade255bb1e366ebb0bac3314b06d927f))
* **web-ui:** report running and cancelled tool calls in the history ([10f168a](https://github.com/cedricziel/assistant/commit/10f168afad942737aa399f385b72eca74849b0bf))

## [0.3.4](https://github.com/cedricziel/assistant/compare/v0.3.3...v0.3.4) (2026-11-28)


### Features

* **tool-executor:** offer wait_for_action ([5f50605](https://github.com/cedricziel/assistant/commit/5f5060517b630ea18c2e54b4a9805dda044650f2))


### Bug Fixes

* **app:** cap surface entries at the message column width ([402f9a8](https://github.com/cedricziel/assistant/commit/402f9a825ecb202def507ba7d8a04532fbf28352))
* **ci:** pin the Rust toolchain in the macOS release job ([e70d016](https://github.com/cedricziel/assistant/commit/e70d016cf729d412f533137da6fd3b201e112921))
* **ci:** pin the Rust toolchain in the macOS release job ([808c581](https://github.com/cedricziel/assistant/commit/808c5819611d5bcfe4f01150dd3c100ae07533c8))

## [0.3.3](https://github.com/cedricziel/assistant/compare/v0.3.2...v0.3.3) (2026-11-28)


### Features

* **app:** answer in-turn surface interactions ([45de5b2](https://github.com/cedricziel/assistant/commit/45de5b205c79039e43f63da25304adee6cc52e84))
* **app:** answer in-turn surface interactions ([ba6ba7e](https://github.com/cedricziel/assistant/commit/ba6ba7efdc601079a45b2fe20c2a156206071d6e))
* **app:** edit, regenerate and branch picker in the chat timeline ([4093363](https://github.com/cedricziel/assistant/commit/409336392c39fb53e05718115f56a548b8d34d53))
* **app:** post-turn surface actions ([90e3798](https://github.com/cedricziel/assistant/commit/90e379808229b991b12195cf4725c56d390493b3))
* **app:** post-turn surface actions ([be4989a](https://github.com/cedricziel/assistant/commit/be4989a78f9b2d78bef76dbe0872c55b5d5fb9c7))
* **app:** regenerate with another model ([6769c6f](https://github.com/cedricziel/assistant/commit/6769c6f0e7bd10ff70bbb7b4ced70e56dfb7823b))
* **app:** regenerate with another model ([878381c](https://github.com/cedricziel/assistant/commit/878381cd041d73a6e939b3f650b9ae77deb70755))
* **app:** stream surface_update into the live timeline ([08f128c](https://github.com/cedricziel/assistant/commit/08f128c52a063aa19b95398768f9b462825a8699))
* **app:** stream surface_update into the live timeline ([81d79b9](https://github.com/cedricziel/assistant/commit/81d79b98f10f31602453cf7483575f008ca351bf))
* **app:** surfaces in conversation history ([011e0c7](https://github.com/cedricziel/assistant/commit/011e0c71a9026aa73433d3a6324ccdfc36687f01))
* **app:** surfaces in conversation history ([636f98e](https://github.com/cedricziel/assistant/commit/636f98ebc1a0735d74a54ce207b1f9fbc4402162))
* **cli,web-ui:** enable tool approvals and questions in web chat ([8bcd127](https://github.com/cedricziel/assistant/commit/8bcd127cc559933ed24377dbbedbbf29420e479f))
* **cli,web-ui:** enable tool approvals and questions in web chat ([ce5f24b](https://github.com/cedricziel/assistant/commit/ce5f24bee0c68d5806def4c054dfb7061cee57a9))
* **tool-executor:** register render-surface and advertise it on web ([2b9e9fd](https://github.com/cedricziel/assistant/commit/2b9e9fd6954635579be46e3f89c444effe37d407))
* **tool-executor:** register render-surface and advertise it on web ([c8ac10b](https://github.com/cedricziel/assistant/commit/c8ac10bee7886d780cfb375ea57adcffb10dfcde))


### Bug Fixes

* **ci:** install Rust targets for iOS and macOS release builds ([c17bb9f](https://github.com/cedricziel/assistant/commit/c17bb9fc2d5573ea20d380a1b3b57da68db189d9))
* **ci:** install Rust targets for iOS and macOS release builds ([af5f5b2](https://github.com/cedricziel/assistant/commit/af5f5b2b8e8f3af44a4d4263c86a75bc6422271e))

## [0.3.2](https://github.com/cedricziel/assistant/compare/v0.3.1...v0.3.2) (2026-11-27)


### Features

* **app:** A2UI renderer adapter ([a398ead](https://github.com/cedricziel/assistant/commit/a398ead2612a86181f48566abf3483ca3f0cece5))
* **app:** add data table tool result view ([0744ee9](https://github.com/cedricziel/assistant/commit/0744ee92753a844d6cf9572f85920dce565d7693))
* **app:** add FeedbackButtons and FeedbackCommentField elements ([3a946b6](https://github.com/cedricziel/assistant/commit/3a946b629cd8a2420324dcdb1b58611359754ddc))
* **app:** add McpAppFrame to render MCP Apps in a sandbox ([38de806](https://github.com/cedricziel/assistant/commit/38de8067b36fe855552bc3d9508450f0e5c35588))
* **app:** add PermissionRuleTile element ([17ce67c](https://github.com/cedricziel/assistant/commit/17ce67c60e956d6ba0b821bae7edf4061792a1de))
* **app:** add the A2UI renderer adapter ([04f6860](https://github.com/cedricziel/assistant/commit/04f68609955789cc99e32f0baf5fcb04b5baa9fd))
* **app:** add the MCP App host bridge and CSP builder ([7a71cea](https://github.com/cedricziel/assistant/commit/7a71cead2329b3dc71e78b4353a67091145c0535))
* **app:** add TimelineEntryShell with footer slot and awaitingInput ([769313f](https://github.com/cedricziel/assistant/commit/769313fc73870e4a99eeceb9a62b2406841a0259))
* **app:** admins review and revoke members' saved approvals ([a50b1fe](https://github.com/cedricziel/assistant/commit/a50b1fe0f2cbc14f39a934933570c54c870c3642))
* **app:** admins review and revoke members' saved approvals ([0666919](https://github.com/cedricziel/assistant/commit/0666919b27632913d0248f4d3cfe4808651ec551))
* **app:** approve tool calls in chat ([d62a219](https://github.com/cedricziel/assistant/commit/d62a2196dd622c45eaedc6f25b1e61235c2077da))
* **app:** approve tool calls in chat ([2a0c082](https://github.com/cedricziel/assistant/commit/2a0c0821c090920f67cb1ebe04ef1cf5b511ab63))
* **app:** archive action and Archived section ([12f2e08](https://github.com/cedricziel/assistant/commit/12f2e0872b2684c8a63ee0a2b5fb25de246f67b7))
* **app:** archive action and Archived section ([d4e87e1](https://github.com/cedricziel/assistant/commit/d4e87e1bb67ab0cfcd1b1c8370557e549eaea2e9))
* **app:** branch-aware history and switch-branch wiring ([59d50aa](https://github.com/cedricziel/assistant/commit/59d50aaed7ab7f4c6ddc0ecfe289515916ce26fd))
* **app:** branch-aware history and switch-branch wiring ([59c200d](https://github.com/cedricziel/assistant/commit/59c200d077167fd98be8a4e599ef30bec55b853e))
* **app:** BranchPicker and MessageEditor elements ([9550177](https://github.com/cedricziel/assistant/commit/95501772ab49e5782bf1aae0f1d562b6eaee9c62))
* **app:** carry the MCP App on tool call records ([8771c73](https://github.com/cedricziel/assistant/commit/8771c73b3ce3681d78394a7d40d1ad4967f16ca9))
* **app:** chat thread layout and viewport ([d6b5df7](https://github.com/cedricziel/assistant/commit/d6b5df7abe637f178708ea21bf21dbcf6894bf3a))
* **app:** chat thread layout and viewport ([cf3d9aa](https://github.com/cedricziel/assistant/commit/cf3d9aa51d3343875402f056e59222d9523df607))
* **app:** ChatMarkdownScope and ThinkingBody ([8c4eb33](https://github.com/cedricziel/assistant/commit/8c4eb33d08af4f43dc2e9f17518fa6b5c36110fd))
* **app:** ChatMarkdownScope and ThinkingBody ([7b7e84b](https://github.com/cedricziel/assistant/commit/7b7e84bb0286717393251b359f5d118e64796aab))
* **app:** code file and code diff result views ([28440c3](https://github.com/cedricziel/assistant/commit/28440c3d0bc04d062f1313dadbfc92cf876ec6ac))
* **app:** code file and code diff result views ([47c7df0](https://github.com/cedricziel/assistant/commit/47c7df0d9f4d3cbb94f2c8dfcdd341da76087f17))
* **app:** CodeBlock element ([c7fe2b7](https://github.com/cedricziel/assistant/commit/c7fe2b7a3695a71b812aaeaf810c885fd99d9910))
* **app:** composer focus order and keyboard flow ([f1527a3](https://github.com/cedricziel/assistant/commit/f1527a34f032f5b40baba492f7329d6cf517eb51))
* **app:** composer focus order and keyboard flow ([753d5d3](https://github.com/cedricziel/assistant/commit/753d5d343d02271d201886d14895a0a307a548ce))
* **app:** conversation row actions ([3d978f7](https://github.com/cedricziel/assistant/commit/3d978f741b7a17fd783395bc6f0bdcf07a598369))
* **app:** conversation row actions ([9b2a0fe](https://github.com/cedricziel/assistant/commit/9b2a0fe311bae3aa89c13c8ea5ba7aa29b7da6e0))
* **app:** data table result view ([acf2c88](https://github.com/cedricziel/assistant/commit/acf2c8844bba46cbecc1094857b048b5507f768b))
* **app:** edit, regenerate and retry in ChatNotifier ([5d03aa7](https://github.com/cedricziel/assistant/commit/5d03aa788904ec261b995945748d1c0f174e8d8d))
* **app:** edit, regenerate and retry in ChatNotifier ([4d93392](https://github.com/cedricziel/assistant/commit/4d93392b0fe3bcbe7f9e2780a5ba2108cb2ad31f))
* **app:** FeedbackButtons and FeedbackCommentField elements ([22bc81d](https://github.com/cedricziel/assistant/commit/22bc81d1232175b3f3cc3a2b86628ff4f4edf88c))
* **app:** highlighted search result elements ([b4fd417](https://github.com/cedricziel/assistant/commit/b4fd4170700f81aa7ba886fa7d18ba183490c059))
* **app:** honour reduced motion in thread viewport and typing indicator ([e815df5](https://github.com/cedricziel/assistant/commit/e815df5cb71b65f53a38700bdf8f314c7c2a7295))
* **app:** honour reduced motion in thread viewport and typing indicator ([85a9a49](https://github.com/cedricziel/assistant/commit/85a9a49c55f73320d66850b57e5662531be68bbb))
* **app:** install the tool result renderer scope in the chat screen ([c6dedc9](https://github.com/cedricziel/assistant/commit/c6dedc90b467460bdc35bbb9706f10df65b76b49))
* **app:** install the tool result renderer scope in the chat screen ([2e5a190](https://github.com/cedricziel/assistant/commit/2e5a190739e5ceb39690a14bc5c367e3155a0f70))
* **app:** interaction stream events and API calls ([7af8ef3](https://github.com/cedricziel/assistant/commit/7af8ef33e90a07895aa8865df5bf62f81b463029))
* **app:** interaction stream events and API calls ([d036e89](https://github.com/cedricziel/assistant/commit/d036e8997b9d526fc2b69c2daafc0c960897182e))
* **app:** JSON tree for structured data in the generic tool view ([a9dc887](https://github.com/cedricziel/assistant/commit/a9dc8875af045e4df63e54acfee6f579accee0f9))
* **app:** JSON tree for structured data in the generic tool view ([44ba97f](https://github.com/cedricziel/assistant/commit/44ba97fbdbadc00a37ef12f5c5957053eb2c769c))
* **app:** lift SubagentBody and CommandBody into assistant_ui ([fc5b91b](https://github.com/cedricziel/assistant/commit/fc5b91b27e23601fd33f9a6cc1b1a6f3626a258f))
* **app:** link preview and plan result views ([04ba644](https://github.com/cedricziel/assistant/commit/04ba64458b7c466d9103190df56cf16894480b43))
* **app:** link preview and plan result views ([25bf310](https://github.com/cedricziel/assistant/commit/25bf31070b13d3cb519a800611f854366c464cf6))
* **app:** listen for follow-up suggestions after done ([acb8c6c](https://github.com/cedricziel/assistant/commit/acb8c6c68e949e245e30ad67d9e0d4b65b33a75c))
* **app:** listen for follow-up suggestions after done ([0674633](https://github.com/cedricziel/assistant/commit/06746330db6584efed1f6a127d165eb3df971ea9))
* **app:** message feedback model and controller ([8c5315c](https://github.com/cedricziel/assistant/commit/8c5315ce5b15aba99d94b6d42c6553c29c43dfa5))
* **app:** MessageBubble, MessageBody and TypingIndicator ([4117d1b](https://github.com/cedricziel/assistant/commit/4117d1b79c767cb9ae3ccb91dba355e5bfa6ad67))
* **app:** MessageBubble, MessageBody and TypingIndicator ([fb5019c](https://github.com/cedricziel/assistant/commit/fb5019c3f2c2b9a91e0c18735561081bdae053be))
* **app:** notify on approval requests when backgrounded ([768db4c](https://github.com/cedricziel/assistant/commit/768db4c3008b345d7a862111f17e5cdca071be44))
* **app:** notify on approval requests when backgrounded ([e419df8](https://github.com/cedricziel/assistant/commit/e419df8836f7765531d9995632e36e980ce4bfeb))
* **app:** PermissionRuleTile element ([06e560b](https://github.com/cedricziel/assistant/commit/06e560b417a85ebdbe1818569e7bd20c10b4dac8))
* **app:** pinned group and selection in the conversation list ([9ac0be3](https://github.com/cedricziel/assistant/commit/9ac0be38f4345e43ceade41f51579fc37f5754da))
* **app:** pinned group and selection in the conversation list ([8c381f6](https://github.com/cedricziel/assistant/commit/8c381f6ee7627b63d65647a43f2ea077f104ba31))
* **app:** QuestionCard element ([a5bc31f](https://github.com/cedricziel/assistant/commit/a5bc31f8ca3d7a043a07067d76f7f33c95e4a08c))
* **app:** RegenerateMenuButton and branch entries in buildMessageActions ([f9fbd06](https://github.com/cedricziel/assistant/commit/f9fbd06f83179f20e1d43f5e3aea4e7cdc4e829d))
* **app:** RegenerateMenuButton and branch entries in buildMessageActions ([5afd23b](https://github.com/cedricziel/assistant/commit/5afd23bc658f0806377515599389ad480c5258a5))
* **app:** render follow-up chips above the composer ([78ba913](https://github.com/cedricziel/assistant/commit/78ba91375a01a164cf5fa9ad22c22e7255658e95))
* **app:** render follow-up chips above the composer ([a5f9a8c](https://github.com/cedricziel/assistant/commit/a5f9a8c229f5694ce68489930f379526da6567a8))
* **app:** render markdown code fences through CodeBlock ([a101c8e](https://github.com/cedricziel/assistant/commit/a101c8e7f5ac97108ea988b184e58d20d5b5c62d))
* **app:** render markdown code fences through CodeBlock ([56ebfe7](https://github.com/cedricziel/assistant/commit/56ebfe7b43b9d743905cc03fe78d7122dd75d184))
* **app:** render MCP Apps below their tool call ([08d51a4](https://github.com/cedricziel/assistant/commit/08d51a41c35298d2a1eb4f5718d315645290cd13))
* **app:** render the MCP App below its tool call chip ([e192a18](https://github.com/cedricziel/assistant/commit/e192a182102ebb37210bec7e1feaccf6fdf56d33))
* **app:** search conversations from the sidebar ([8e4823c](https://github.com/cedricziel/assistant/commit/8e4823c0de02ce3b5d8f5c9c8eebd6b448bc672e))
* **app:** search conversations from the sidebar ([3c7bec4](https://github.com/cedricziel/assistant/commit/3c7bec477f482d4cddf54e3a5603a55b229ad930))
* **app:** semantics for message bubbles and timeline headers ([55794a9](https://github.com/cedricziel/assistant/commit/55794a9e31fc3916326ac9e526a89185f4f25324))
* **app:** semantics for message bubbles and timeline headers ([d544d50](https://github.com/cedricziel/assistant/commit/d544d50423a0e5e7b8b816d5549a54bde38219e9))
* **app:** show message feedback in the chat thread ([e45adb3](https://github.com/cedricziel/assistant/commit/e45adb39aed131063269e250b4c0c08794f28a58))
* **app:** show message feedback in the chat thread ([dc8b351](https://github.com/cedricziel/assistant/commit/dc8b351b0593dd0f161852716aff966706fb7f89))
* **app:** show per-message timing from done frames and history ([eaac138](https://github.com/cedricziel/assistant/commit/eaac138be2c2c354c5182f3dd749626ea7092c00))
* **app:** show per-message timing from done frames and history ([f67bb05](https://github.com/cedricziel/assistant/commit/f67bb05ceb1d87e57421ebcd3f018fc1f593937c))
* **app:** show Persona starter prompts in the empty chat ([f62291d](https://github.com/cedricziel/assistant/commit/f62291d5ba8795d5c231aea7c2732fe8f39784f3))
* **app:** show Persona starter prompts in the empty chat ([64247b1](https://github.com/cedricziel/assistant/commit/64247b10bd9439892d84aaa528dfa2068ea6a71b))
* **app:** show Stopped after reload ([b893118](https://github.com/cedricziel/assistant/commit/b893118fa66a064373ffc9b1c67a9afd9edfd868))
* **app:** stream edit and regenerate responses ([1a1a777](https://github.com/cedricziel/assistant/commit/1a1a77797b2868552e6d41bca2c3dc1a2fddc027))
* **app:** stream edit and regenerate responses ([0fd13c8](https://github.com/cedricziel/assistant/commit/0fd13c8f5445074df4b36dcac5eb48a028a1af95))
* **app:** SubagentBody and CommandBody ([87ed1cd](https://github.com/cedricziel/assistant/commit/87ed1cd0e0b3fbea580e9e359b3b496db71d956b))
* **app:** surface URL policy, regex cap and link confirmation ([7b6b316](https://github.com/cedricziel/assistant/commit/7b6b3161dbf728e9bf436e790d906281b257d358))
* **app:** surface URL policy, regex cap and link confirmation ([796163b](https://github.com/cedricziel/assistant/commit/796163b2a24be47bb59f96c021778fc16ab47249))
* **app:** terminal and sources result views ([bc4dd15](https://github.com/cedricziel/assistant/commit/bc4dd157e3e32595aeff0dbe90ad3c73463cdee2))
* **app:** terminal and sources result views ([914868b](https://github.com/cedricziel/assistant/commit/914868b5628e0bf2517ee111a31bd34411e3537e))
* **app:** TimelineEntryShell with footer slot and awaitingInput ([7d9ab6e](https://github.com/cedricziel/assistant/commit/7d9ab6ec1e9f0ff5d0779567f00ebcb55f94d325))
* **app:** tool approvals settings section ([ac63561](https://github.com/cedricziel/assistant/commit/ac6356172762baf81ff8c416c9b493b005c4adf0))
* **app:** tool approvals settings section ([ac82172](https://github.com/cedricziel/assistant/commit/ac8217277856659eaa216d99e3d7bafe6091f5c3))
* **app:** tool result renderer registry with compact tap-to-expand ([46c0961](https://github.com/cedricziel/assistant/commit/46c096170d8ebd02d4724ae0bdb0b9c6e7147700))
* **app:** tool result renderer registry with compact tap-to-expand ([e4a6b64](https://github.com/cedricziel/assistant/commit/e4a6b648d88cfe8d75a9f1d934146147b3d04313))
* **app:** ToolCallBody with tool result resolver scope ([a49af99](https://github.com/cedricziel/assistant/commit/a49af99138c56f8ef44201948148180e3690817a))
* **app:** ToolCallBody with tool result resolver scope ([fda6ea2](https://github.com/cedricziel/assistant/commit/fda6ea2f38a7997f8888192b88230b7be33167f1))
* **app:** turn lifecycle events drive chat announcements ([5e58a76](https://github.com/cedricziel/assistant/commit/5e58a76b3adffbd5e5fac04070c5a22366075433))
* **app:** turn lifecycle events drive chat announcements ([d73dcfb](https://github.com/cedricziel/assistant/commit/d73dcfb983afdd30ebd4dd41f5a715a858506b46))
* **assistant_ui:** add surface model and SurfaceFrame element ([886b663](https://github.com/cedricziel/assistant/commit/886b66320b81702473e3ac8ba7b30095fb8232d4))
* **assistant_ui:** surface model and SurfaceFrame element ([9e9eed8](https://github.com/cedricziel/assistant/commit/9e9eed884d1c238a0461bdef5a2629e3565ab4ae))
* **cli:** report OpenRouter key health in doctor ([1d64b84](https://github.com/cedricziel/assistant/commit/1d64b8476a8e5db2f496ca8da91b3a714d0262dc))
* **cli:** report OpenRouter key health in doctor ([1b362f8](https://github.com/cedricziel/assistant/commit/1b362f82dff4eef67a9254d7d35dea7ee5747c4b))
* **core:** remaining tool render data contracts ([92ae627](https://github.com/cedricziel/assistant/commit/92ae627a6275509789dabe2ed61579c0f4cb9e0a))
* **examples:** add an MCP Apps demo server on the official SDKs ([13a627d](https://github.com/cedricziel/assistant/commit/13a627d385a4735c85d7850163ece1d8f40cbc50))
* **interfaces:** pass voice recordings into the turn ([8da6913](https://github.com/cedricziel/assistant/commit/8da6913522cfdfdffd898de3baab5c91e138c830))
* **interfaces:** pass voice recordings into the turn ([fcba15d](https://github.com/cedricziel/assistant/commit/fcba15d09894c49148f8848d85844663293b6424))
* **llm-provider:** add an OpenRouter image generation provider ([f90293c](https://github.com/cedricziel/assistant/commit/f90293c04e4e7359013f01b4e3552a8388acef78))
* **llm-provider:** add an OpenRouter image generation provider ([8938847](https://github.com/cedricziel/assistant/commit/8938847552aca6a9c2cf2fbd89f4f61fe58551b4))
* **llm-provider:** return images from OpenRouter chat replies ([4f2c045](https://github.com/cedricziel/assistant/commit/4f2c045a5f382b0255682f9aec13ac5fccbf7cad))
* **llm-provider:** return images from OpenRouter chat replies ([d5c4b78](https://github.com/cedricziel/assistant/commit/d5c4b78008c58ac1c489e545288d0ad76bb9f649))
* **llm-provider:** send voice notes to OpenRouter models as input_audio ([8965964](https://github.com/cedricziel/assistant/commit/8965964f5a893b0e857518cdacb7aead0a679d70))
* **llm-provider:** send voice notes to OpenRouter models as input_audio ([31435e4](https://github.com/cedricziel/assistant/commit/31435e48f8cc3e9d989513537d02e4d7d47100f3))
* **llm-provider:** speak OpenRouter replies to voice turns ([abde5d7](https://github.com/cedricziel/assistant/commit/abde5d7418bdcef3814432e4875aa33cc0a33e05))
* **llm-provider:** speak OpenRouter replies to voice turns ([45b5fd6](https://github.com/cedricziel/assistant/commit/45b5fd6570d39b3c9ac726563ae4589f3f81699f))
* **llm-provider:** validate image requests against the OpenRouter catalog ([b5cde51](https://github.com/cedricziel/assistant/commit/b5cde5189c3965de86a61aef41b7aecdcadfd0a9))
* **llm-provider:** validate image requests against the OpenRouter catalog ([f1d972f](https://github.com/cedricziel/assistant/commit/f1d972f0efff7d5b670661a97646439ca9fb7ef3))
* **mcp-client:** forward MCP structuredContent as tool data ([7ff93fa](https://github.com/cedricziel/assistant/commit/7ff93fa3b2de4cad3ea68dda0f94a55303a85b4d))
* **mcp-server:** run run-prompt as a task for task-aware clients ([54b8acd](https://github.com/cedricziel/assistant/commit/54b8acd0d2338070da04535172cb5297005f70cb))
* **mcp-server:** run run-prompt as a task for task-aware clients ([be9b5d9](https://github.com/cedricziel/assistant/commit/be9b5d914176f8155730f239d62022643a80d6c8))
* **runtime:** answer voice turns with speech ([2164909](https://github.com/cedricziel/assistant/commit/2164909b50a342b0a83976aaa4ce3a40c6bf096b))
* **runtime:** answer voice turns with speech ([d27d414](https://github.com/cedricziel/assistant/commit/d27d414a1de1aa3ca6f42011c86c748c5ca82995))
* **runtime:** approve tool calls through interactions, with saved rules ([a911133](https://github.com/cedricziel/assistant/commit/a911133b019e75b13246d7d24792f077600db02e))
* **runtime:** approve tool calls through interactions, with saved rules ([2af10a6](https://github.com/cedricziel/assistant/commit/2af10a644680a551b013f9b724393774f958b8b0))
* **runtime:** ask-user tool ([2b8a2b8](https://github.com/cedricziel/assistant/commit/2b8a2b852bb26d7d9b8fbbdba4d119bc17b0052a))
* **runtime:** ask-user tool ([56cc9c3](https://github.com/cedricziel/assistant/commit/56cc9c3d1028aaa3913dba22041a65cc741af7b5))
* **runtime:** carry voice recordings as audio blocks for the current turn ([9c0daa4](https://github.com/cedricziel/assistant/commit/9c0daa4d33e03e74e135c7a0345dc94b4322d042))
* **runtime:** carry voice recordings as audio blocks for the current turn ([31381cf](https://github.com/cedricziel/assistant/commit/31381cfead05e35eabdcd0e2eed2f4711437e9e7))
* **runtime:** edit and regenerate turn anchors with idempotent redelivery ([2a9d5ae](https://github.com/cedricziel/assistant/commit/2a9d5ae376e958f99fb3e67a780585b289e6fae9))
* **runtime:** edit and regenerate turn anchors with idempotent redelivery ([4270e29](https://github.com/cedricziel/assistant/commit/4270e29122e57a0793e07be418e0c8cb2fa811a4))
* **runtime:** interaction stream events and end-of-run cleanup ([4462f06](https://github.com/cedricziel/assistant/commit/4462f0621df24a75990a28847666b122cb32805e))
* **runtime:** interaction stream events and end-of-run cleanup ([fca1168](https://github.com/cedricziel/assistant/commit/fca11687c9268032278385aa0abc0f8026392914))
* **runtime:** relay run events across processes over the bus ([fa0b23e](https://github.com/cedricziel/assistant/commit/fa0b23e4853a60de4b059084641cf0142e70a144))
* **runtime:** relay run events across processes over the bus ([f379487](https://github.com/cedricziel/assistant/commit/f379487a98477684013913295554cfa8b9437a33))
* **runtime:** store media generated with a final answer as attachments ([37f497f](https://github.com/cedricziel/assistant/commit/37f497f3c5ee43f8f7be9ac89b7e77a1defd16ef))
* **runtime:** store media generated with a final answer as attachments ([8addc21](https://github.com/cedricziel/assistant/commit/8addc2178fb5bbdb9119eb04859bba4134bc4863))
* **runtime:** surface_action interaction kind for in-turn waits ([6553982](https://github.com/cedricziel/assistant/commit/6553982cf8e5ca2f4401f75b1eed905e17379b2c))
* **runtime:** surface_action interaction kind for in-turn waits ([5d510a7](https://github.com/cedricziel/assistant/commit/5d510a79270fe504d0766a0e24c8bca1c293f868))
* **storage:** archive conversations ([5fac8c7](https://github.com/cedricziel/assistant/commit/5fac8c7948629f8cd5b6b695207020373f6a87d5))
* **storage:** archive conversations ([4ceb814](https://github.com/cedricziel/assistant/commit/4ceb81440ad0d6137f39b5c67b87cd3a644e0a01))
* **storage:** conversation search on ConversationStore ([46902b6](https://github.com/cedricziel/assistant/commit/46902b67fb77aa894781e566320ce43e5ef99e63))
* **storage:** conversation search on ConversationStore ([94a960d](https://github.com/cedricziel/assistant/commit/94a960d84975c20a1d40c9fe01ca3d0e1751529f))
* **storage:** full-text index over user and assistant messages ([2e87a9b](https://github.com/cedricziel/assistant/commit/2e87a9b466871f88184c95774b721f7e8e834f00))
* **storage:** full-text index over user and assistant messages ([1904dca](https://github.com/cedricziel/assistant/commit/1904dca39733a0139e48de67a673e664012d0420))
* **tool-executor:** add plan-update built-in producing plan render data ([c14ddcd](https://github.com/cedricziel/assistant/commit/c14ddcd17ca359014b94e4d6245d7b780975ea49))
* **tool-executor:** add the image-generate tool ([8b84bd3](https://github.com/cedricziel/assistant/commit/8b84bd3251c327333444249f22c5f343937efe72))
* **tool-executor:** add the image-generate tool ([4fc5f70](https://github.com/cedricziel/assistant/commit/4fc5f7095575ffdc87c3f37e0d7a5a529c40ec0f))
* **tool-executor:** code diff data for file-edit and file-write ([7e190cb](https://github.com/cedricziel/assistant/commit/7e190cb95ee05f739ed481fe725cce4836ff3c16))
* **tool-executor:** code diff data for file-edit and file-write ([53675c8](https://github.com/cedricziel/assistant/commit/53675c88267cdc302cb785073da2a053294ae71c))
* **tool-executor:** data table render data for list-tasks and process list ([547543c](https://github.com/cedricziel/assistant/commit/547543c985527623bb5d1eedac1bfb25513f77ae))
* **tool-executor:** link preview and code file data for web-fetch and file-read ([ae0dc83](https://github.com/cedricziel/assistant/commit/ae0dc83287076c7114f337d3a093660583b49678))
* **tool-executor:** link preview and code file data for web-fetch and file-read ([f654357](https://github.com/cedricziel/assistant/commit/f654357eab0ac0c084556b47fd22f14524810ca0))
* **tool-executor:** plan-update built-in producing plan render data ([21a090a](https://github.com/cedricziel/assistant/commit/21a090a06cca868ed4beb945ef0a5ea3d0835e13))
* **tool-executor:** publish data_table render data for list-tasks and process list ([4184969](https://github.com/cedricziel/assistant/commit/4184969d497c0e212efa8dec001bfe260dee1ab8))
* **transcription:** add an OpenRouter text-to-speech provider ([2c7d034](https://github.com/cedricziel/assistant/commit/2c7d034e416a7ccb16468b12389be13697afa672))
* **transcription:** add an OpenRouter text-to-speech provider ([fd1435d](https://github.com/cedricziel/assistant/commit/fd1435d3ebde62274612b8880297792789508306))
* **transcription:** build OpenRouter TTS from config and honor [tts] format ([2167268](https://github.com/cedricziel/assistant/commit/2167268cfdb298e55275efbcbaa24e4034944a28))
* **transcription:** build OpenRouter TTS from config and honor [tts] format ([22a4f17](https://github.com/cedricziel/assistant/commit/22a4f17ccf6368ff11ff3da0b40219815f228f28))
* **transcription:** build the OpenRouter provider from config ([49eec38](https://github.com/cedricziel/assistant/commit/49eec38496212ae0fce6409b3632f8ed395b6db3))
* **transcription:** validate OpenRouter TTS settings against the catalog ([b21b98b](https://github.com/cedricziel/assistant/commit/b21b98b96704488258541cad5719d2463b504759))
* **transcription:** validate OpenRouter TTS settings against the catalog ([f7b95d4](https://github.com/cedricziel/assistant/commit/f7b95d415a52fe5f5b809dc1587bca61755e9d2f))
* **web-ui:** add GET /api/conversations/search ([b235c57](https://github.com/cedricziel/assistant/commit/b235c57ab88dc08777501b3ad7bffa22315ba0e3))
* **web-ui:** archive via PATCH and archived listing ([5f242fe](https://github.com/cedricziel/assistant/commit/5f242feba484745876a3f29729eb3e7541c097f3))
* **web-ui:** archive via PATCH and archived listing ([dc67841](https://github.com/cedricziel/assistant/commit/dc678413c1b67c5ed50032815965ae28d6d176fc))
* **web-ui:** branch metadata and switch-branch endpoint ([c566840](https://github.com/cedricziel/assistant/commit/c5668409f5e5373acf84a1c4042274d3df752a8c))
* **web-ui:** branch metadata and switch-branch endpoint ([0fa5a7f](https://github.com/cedricziel/assistant/commit/0fa5a7f949ae0caf451c88375e0787112c9428b0))
* **web-ui:** edit and regenerate message endpoints ([e342fab](https://github.com/cedricziel/assistant/commit/e342fabc68f059b4b5ef94ad999ba3ded871fd23))
* **web-ui:** edit and regenerate message endpoints ([b083690](https://github.com/cedricziel/assistant/commit/b083690af8fdc601e01bcc599b9f130ac0a670be))
* **web-ui:** expose the link allowlist on /api/capabilities ([ad022e4](https://github.com/cedricziel/assistant/commit/ad022e42215bde4ea05cfe53b225709cc1a98980))
* **web-ui:** GET /api/conversations/search ([f59628c](https://github.com/cedricziel/assistant/commit/f59628c4aa5c5a51dcd4088297b38f72df5b759e))
* **web-ui:** keep the voice recording and accept voice without transcription ([a10b56f](https://github.com/cedricziel/assistant/commit/a10b56f4de04ef768b2cf4094901cf47fd940b2f))
* **web-ui:** list interactions and report awaiting_input ([8285eec](https://github.com/cedricziel/assistant/commit/8285eec88974a4b543ed66b3084d559599214681))
* **web-ui:** list interactions and report awaiting_input ([ab06cfc](https://github.com/cedricziel/assistant/commit/ab06cfce7e1841cf4e8b0c55085eb075f6735a43))
* **web-ui:** list models and regenerate with a model ([82a4133](https://github.com/cedricziel/assistant/commit/82a41330325e5247002ac3e61a27d12817bc5e83))
* **web-ui:** list models and regenerate with a model ([58fc9e7](https://github.com/cedricziel/assistant/commit/58fc9e73b4b03d8ac615cb67feeb00f6efc399cd))
* **web-ui:** persist the partial reply of a cancelled turn ([507a204](https://github.com/cedricziel/assistant/commit/507a204a6bfae91162c08714d08a363622ed1de9))
* **web-ui:** persist the partial reply of a cancelled turn ([89f2559](https://github.com/cedricziel/assistant/commit/89f2559cfcd1df8f5fa0d68597c6b16fd224b161))
* **web-ui:** post-turn surface actions ([e7477a9](https://github.com/cedricziel/assistant/commit/e7477a925d50cbc59394fb62dae1f28221355a91))
* **web-ui:** post-turn surface actions ([187915d](https://github.com/cedricziel/assistant/commit/187915d226a58caed4ac9c91fc4328007359325d))
* **web-ui:** push the turn owner when an interaction waits ([804ce0a](https://github.com/cedricziel/assistant/commit/804ce0a23ef475d45750fab77a8db60715541cfe))
* **web-ui:** push the turn owner when an interaction waits ([e8397a9](https://github.com/cedricziel/assistant/commit/e8397a9ceb0c94850506fc174e890c6be8416c73))
* **web-ui:** regenerate OpenAPI spec and Dart client for archiving ([061a56e](https://github.com/cedricziel/assistant/commit/061a56ed7e8dfea0ade046ca9a2409c64d4a466f))
* **web-ui:** run voice turns on the shared turn runner ([3fd46d0](https://github.com/cedricziel/assistant/commit/3fd46d012638d1b2c5b3a275b4e45e15d797891b))
* **web-ui:** run voice turns on the shared turn runner ([f9cc0eb](https://github.com/cedricziel/assistant/commit/f9cc0eb37ee1ec97e6b04473393bb5e6925118b7))
* **web-ui:** suggestion phase on the shared turn runner ([dcb9679](https://github.com/cedricziel/assistant/commit/dcb967956d8090fa81dfd6cdb612703eb5b4deb9))
* **web-ui:** suggestion phase on the shared turn runner ([9428267](https://github.com/cedricziel/assistant/commit/94282674c7705ad20c24770bec09a60b36392306))
* **web-ui:** surfaces in conversation history ([8caea74](https://github.com/cedricziel/assistant/commit/8caea74ab25c0e64b79003e5b920e4b1c18a3a96))
* **web-ui:** typed done frame with timing, and timing in history ([9263c1a](https://github.com/cedricziel/assistant/commit/9263c1a6024710dbbaa38d6636c6ccb9f3384253))
* **web-ui:** typed done frame with timing, and timing in history ([9cfaad7](https://github.com/cedricziel/assistant/commit/9cfaad795fb62d9b03445c32d059407c484af288))


### Bug Fixes

* **app:** answer a decline with the fourth respond variant ([e1e657c](https://github.com/cedricziel/assistant/commit/e1e657cc225584190f5455e6d65341cca2895fdf))
* **app:** bind an MCP App frame to its tool call and the live backend ([18a0c1e](https://github.com/cedricziel/assistant/commit/18a0c1ef663053351033fcd5a7049be53b04095a))
* **app:** compare an MCP App frame's policy by value ([22e50bb](https://github.com/cedricziel/assistant/commit/22e50bbf6c7482261dac57f78c3fd09661a65377))
* **app:** drop web view messages that arrive after the frame closes ([4ffa97a](https://github.com/cedricziel/assistant/commit/4ffa97a73c1638bd0b2906a895d2a1999a4d4ff5))
* **app:** ignore an MCP App prefers_border that is not a bool ([3c1e65d](https://github.com/cedricziel/assistant/commit/3c1e65d5ba6c88d1506c10f26b44d3b95f45ea45))
* **app:** label icon-only chat controls and size their targets ([361a4e2](https://github.com/cedricziel/assistant/commit/361a4e2dd75726a770ebbde017599d7b81ffbef4))
* **app:** label icon-only chat controls and size their targets ([c674103](https://github.com/cedricziel/assistant/commit/c67410307ecfd8f2311a0adef3be1ec8825ba538))
* **app:** leave a tool call without an MCP App laid out as before ([8844d54](https://github.com/cedricziel/assistant/commit/8844d540508dfcd0d68cece8f08083a23e94a7c5))
* **app:** markdown image placeholder renders with no alt, title or URL ([53cd70c](https://github.com/cedricziel/assistant/commit/53cd70cafe6d8dfcf48d3ecb61f6517f7fe5cf92))
* **app:** move the macOS tray to the tray_manager native API ([4c1ebfe](https://github.com/cedricziel/assistant/commit/4c1ebfee0e356844161b3e3f60e16249719e00e0))
* **app:** rebind an MCP App frame when its app or conversation changes ([3973561](https://github.com/cedricziel/assistant/commit/39735616a05b6c6e5089a76408f01736a1853cf3))
* **app:** rebind an MCP App frame when its policy changes ([28e184f](https://github.com/cedricziel/assistant/commit/28e184f5d270e7638aa165448e85f9911dc17dae))
* **app:** refetch capabilities per space and harden the link dialog ([62dce76](https://github.com/cedricziel/assistant/commit/62dce7639a009601381dbc697c1a52888c139fe8))
* **chat:** bump the conversation epoch when clearing the chat ([e18e796](https://github.com/cedricziel/assistant/commit/e18e79603106494163da8bdbc7c538582d285e2f))
* **chat:** restore the replay turn status from the run id ([a2b6b7e](https://github.com/cedricziel/assistant/commit/a2b6b7ea92e3bfd14fc1402cb04716492fe15053))
* **chat:** scope answer completions and restore replay status ([ab00911](https://github.com/cedricziel/assistant/commit/ab0091137ca26472d76730a6bd54bc3be163820e))
* **core:** derive Persona memory, workspace and attachment paths from the install root ([6c3a8ec](https://github.com/cedricziel/assistant/commit/6c3a8ec8f0edfc9b3fd394a0a03257800bf0dd7b))
* **e2e:** activate Flutter semantics with a centred click ([d1c8aa0](https://github.com/cedricziel/assistant/commit/d1c8aa0b91312f54122bcda47134a6f5aabf91e1))
* **e2e:** activate Flutter semantics with a centred click ([c62f3f9](https://github.com/cedricziel/assistant/commit/c62f3f9123ee8c03dbc1d9df3eb0467463dff33f))
* **interfaces:** keep the Matrix sync token in an injected state dir ([6849319](https://github.com/cedricziel/assistant/commit/68493193c3d565f944b86498fc30f63f0272b5a4))
* **llm-provider:** keep or assign Ollama tool call ids ([64e007e](https://github.com/cedricziel/assistant/commit/64e007e215bf020bd0dca2b0cfa85a83eb64f190))
* **runtime:** decide on audio with the turn's ready provider ([5c4a5e9](https://github.com/cedricziel/assistant/commit/5c4a5e9a467a7c5b56d6f6f982eb3285fcb0230a))
* **runtime:** delegate conversation search through TurnStore ([fb57c41](https://github.com/cedricziel/assistant/commit/fb57c417913db38bda4a1561cf9a96b19219b956))
* **runtime:** drop the duplicated interaction_broker merge artefacts ([bdea9a7](https://github.com/cedricziel/assistant/commit/bdea9a73656e8645ef8ef34ab8b0daf4db9beb39))
* **runtime:** drop the duplicated interaction_broker merge artefacts ([5f69bbe](https://github.com/cedricziel/assistant/commit/5f69bbe73e3cac7cebbe4022f13a6fae0a357780))
* **runtime:** end streamed turns that another process runs ([be1da64](https://github.com/cedricziel/assistant/commit/be1da64699ff1b9856d1f11643f420367b3b106b))
* **runtime:** end streamed turns that another process runs ([7efa8bd](https://github.com/cedricziel/assistant/commit/7efa8bd5dcfe5c95ae4d20a8ea7a365fb4de2bcb))
* **runtime:** read the clock through SystemClock in the interaction sweep ([a383ce0](https://github.com/cedricziel/assistant/commit/a383ce01667ba89c03be0b6eac5af63b1a28c75f))
* **runtime:** skip the spoken fallback when a tool already spoke ([e2974d4](https://github.com/cedricziel/assistant/commit/e2974d4f3236edd3487fc5eddb69d412fc784f83))
* **storage:** apply migrations safely when two processes start at once ([1747c76](https://github.com/cedricziel/assistant/commit/1747c76eef1b728ba966f01580b938e9d39aaed4))
* **storage:** keep in-memory attachment bytes in memory ([d793eef](https://github.com/cedricziel/assistant/commit/d793eefcd08ef28ac52a78019c6d07a034f97299))
* **storage:** renumber messages_fts migration and ADR after main took 065 and 0023 ([791563b](https://github.com/cedricziel/assistant/commit/791563bbe6bcb97116c5e7daf8c599d984239ea6))
* **storage:** stop creating user skills under the real home ([7d19007](https://github.com/cedricziel/assistant/commit/7d1900722afad888db7cf9d0f92a83c9f6501f1e))
* **tool-executor:** resolve configured memory paths without a runtime agent root ([b759b26](https://github.com/cedricziel/assistant/commit/b759b260c0afe73282cd7f75ffd76fc0e1c163ac))
* **transcription:** keep TTS output playable and raw PCM raw ([d711a2e](https://github.com/cedricziel/assistant/commit/d711a2eec27c0d788ba9a20e15dd6f05a6765f44))
* **web-ui:** adapt push test keys to p256 0.14 ([3008bac](https://github.com/cedricziel/assistant/commit/3008baca70da27d7ef170e6cdaa5ac23a956aba3))
* **web-ui:** anchor-aware cancelled reply for branch turns ([8e1f504](https://github.com/cedricziel/assistant/commit/8e1f504f2669fc6dce0dfa569aafe36e6c439442))
* **web-ui:** anchor-aware cancelled reply for branch turns ([2b6cbcf](https://github.com/cedricziel/assistant/commit/2b6cbcf76645d43b117d8ca3b23a9a5b711f360e))
* **web-ui:** drop push subscriptions on logout and recheck recipients ([b1502fd](https://github.com/cedricziel/assistant/commit/b1502fd817f9d43ab613b3e67befebd583fefb76))
* **web-ui:** end the stream at once when a turn is cancelled before it starts ([ba21c0f](https://github.com/cedricziel/assistant/commit/ba21c0f66a9c61396faa5e09fd5b540510b1576d))
* **web-ui:** keep persisting run frames after the client disconnects ([166f5f0](https://github.com/cedricziel/assistant/commit/166f5f04353e3ce67489d273cb469d89b2eaf733))
* **web-ui:** keep Persona files and A2A profiles under the install root ([f6a95ea](https://github.com/cedricziel/assistant/commit/f6a95ea30a4ebf1138b905511d0943050e12ba6c))
* **web-ui:** port remaining push test helpers to p256 0.14 ([88754b3](https://github.com/cedricziel/assistant/commit/88754b3f222f066258aa08db5020ce184c5a50e7))
* **web-ui:** port VAPID push to the p256 0.14 API ([f98bf5d](https://github.com/cedricziel/assistant/commit/f98bf5dd1ade4f70ec8cb18724df95c78b95811c))


### Reverts

* **e2e:** drop the pending-approval visual test ([ec17e4e](https://github.com/cedricziel/assistant/commit/ec17e4e9d10e23d980f19500c275b4efabe07827))

## [0.3.1](https://github.com/cedricziel/assistant/compare/v0.3.0...v0.3.1) (2026-11-25)


### Features

* **auth:** issue MCP-audience tokens with the mcp:execute scope ([60f298b](https://github.com/cedricziel/assistant/commit/60f298b6a5cae613a0256c1ef272b88d957806ff))
* **core:** ask before running anything from a remote MCP skill ([b59f0c5](https://github.com/cedricziel/assistant/commit/b59f0c55103843900a23566bd9aa8d623fc677a9))
* **llm-provider:** honor Retry-After when retrying provider calls ([3d0e74e](https://github.com/cedricziel/assistant/commit/3d0e74efb4bdab931fc0780a0efd43ca85eb01bf))
* **llm-provider:** honor Retry-After when retrying provider calls ([ff94d65](https://github.com/cedricziel/assistant/commit/ff94d65531f5bcb6d490fe2c301a5ab59f8efcd8))
* **llm-provider:** report cached, reasoning and cost usage ([edf7ed9](https://github.com/cedricziel/assistant/commit/edf7ed92b69f04fa979be88bf306fb475c40bdb1))
* **llm-provider:** report cached, reasoning and cost usage ([1f52abb](https://github.com/cedricziel/assistant/commit/1f52abb2404c3a6ad922707a806edbf8c8a6f632))
* **mcp-client:** convert every tool result content type ([8555579](https://github.com/cedricziel/assistant/commit/85555799694d97e9b6c0aff2c34905a8d86b067a))
* **mcp-client:** handle server notifications and convert all content types ([ae45e3e](https://github.com/cedricziel/assistant/commit/ae45e3e6744f3379e478c0fe42521221ade205c2))
* **mcp-client:** handle server notifications and hide app-only tools ([79fcfa6](https://github.com/cedricziel/assistant/commit/79fcfa646eccb7e75f3f701c0562671e4169c4f6))
* **mcp-client:** offer skills that external MCP servers publish ([4df303a](https://github.com/cedricziel/assistant/commit/4df303a2d2266405bdbd8c0598632f708e7c70e8))
* **mcp-client:** poll tasks that external tools return ([c497828](https://github.com/cedricziel/assistant/commit/c49782807f38867b083db0276f70daeab23bb671))
* **mcp-client:** poll tasks that external tools return ([aa9900c](https://github.com/cedricziel/assistant/commit/aa9900cd89562752e2dda6801ed4dc4eb6faaea0))
* **mcp-client:** verify and cache skills that MCP servers publish ([27a2068](https://github.com/cedricziel/assistant/commit/27a2068da388f6fd48824192958554e31af6b0b7))
* **mcp-server:** run tool calls as the calling identity ([41818df](https://github.com/cedricziel/assistant/commit/41818dff558b97d87b18cecb6c86378005c326c5))
* **mcp-server:** run tool calls as the calling identity ([69e9abb](https://github.com/cedricziel/assistant/commit/69e9abb46971645b63857e652ab11c4ca37fdbc3))
* **runtime:** offer the skills MCP servers publish in every space ([50c011c](https://github.com/cedricziel/assistant/commit/50c011c0ffb36788d3582ab8672fa70ad8b804b0))
* **runtime:** reuse the OpenRouter key for the decision model ([2bcc3d4](https://github.com/cedricziel/assistant/commit/2bcc3d4e2d6ff2b96c074c30fdb25f86356d680e))
* **runtime:** reuse the OpenRouter key for the decision model ([75ec779](https://github.com/cedricziel/assistant/commit/75ec779054e3279e4c3d6f4474e9f20a9cf74be1))


### Bug Fixes

* **app:** sign in from the native apps through the system sign-in sheet ([3996dfe](https://github.com/cedricziel/assistant/commit/3996dfe1b1e6575f25b6232020e60880a23038eb))
* **app:** sign in from the native apps through the system sign-in sheet ([960b61d](https://github.com/cedricziel/assistant/commit/960b61d805d377739e2d95ff310af26dc45818ff))
* **app:** sign in on the web through the server's sign-in page ([bcb827d](https://github.com/cedricziel/assistant/commit/bcb827d56ed16e81db16d40e45cb5176a6b3d656))
* **app:** sign in on the web through the server's sign-in page ([f0b7eec](https://github.com/cedricziel/assistant/commit/f0b7eec6a425355a8e21f017a3f16e1314d39a07))
* **app:** upgrade cupertino_http to 3.x for Swift Package Manager support ([3c4c5d3](https://github.com/cedricziel/assistant/commit/3c4c5d36490621186582944d2e64ecf24550a25c))
* **release:** drop the bundle_id option from notarize ([dd0542d](https://github.com/cedricziel/assistant/commit/dd0542d06a55878a9831989fd8c71d0914822a9b))
* **release:** drop the bundle_id option from notarize ([125d166](https://github.com/cedricziel/assistant/commit/125d1663e40a1ed0b9530fced52d516cdf521308))

## [0.3.0](https://github.com/cedricziel/assistant/compare/v0.2.0...v0.3.0) (2026-11-25)


### ⚠ BREAKING CHANGES

* **web-ui:** scope device-flow password checks to an org
* **web-ui:** ask for the email before choosing a sign-in method
* **web-ui:** the --oidc-issuer-url, --oidc-client-id and --oidc-client-secret flags (OIDC_ISSUER_URL, OIDC_CLIENT_ID, OIDC_CLIENT_SECRET) are removed. Configure OIDC per org through PUT /api/orgs/{id}/oidc.

### Features

* **app:** install integrations and manage them per layer ([5a07a77](https://github.com/cedricziel/assistant/commit/5a07a77310047790966c068c24c79226a7583460))
* **auth:** create the initial admin on first start and add admin reset-password ([f66f3cc](https://github.com/cedricziel/assistant/commit/f66f3cc419757bd15e8e2571ad625082ea5148b6))
* **runtime:** give turns their scoped integration tools ([d757748](https://github.com/cedricziel/assistant/commit/d75774892a605b8fab0b3ed4089341ec29a85d78))
* **storage:** add per-org OIDC config store ([88dd390](https://github.com/cedricziel/assistant/commit/88dd390f5ad382bce7b46b81db9cc45efb98e2de))
* **storage:** list users by email across orgs ([d2840eb](https://github.com/cedricziel/assistant/commit/d2840ebac10cefa1a282f749fb9e0c8ef9044a2b))
* **web-ui:** add per-org OIDC settings API ([400ed27](https://github.com/cedricziel/assistant/commit/400ed27540c57f3c377591c42384276bb256b56d))
* **web-ui:** ask for the email before choosing a sign-in method ([33bd30a](https://github.com/cedricziel/assistant/commit/33bd30a085015d0a6e668010f85e07ddc4819129))
* **web-ui:** select the OIDC provider per org ([a552c3c](https://github.com/cedricziel/assistant/commit/a552c3ce966f5385e65a50a60d28a6a501956ce2))


### Bug Fixes

* **auth:** scope OIDC user lookups to the signing-in org ([52d36d4](https://github.com/cedricziel/assistant/commit/52d36d4ab5c3604c2a8d4135cb9ef209fc333e18))
* **backup:** back up the multi-org install tree ([502d8a5](https://github.com/cedricziel/assistant/commit/502d8a55aa5ac8f12f36ecf9d0f41bb4b3cb013b))
* **backup:** back up the multi-org install tree ([0b6cae6](https://github.com/cedricziel/assistant/commit/0b6cae6949ba61f83fb5b7e25b99c8017c014092))
* **backup:** harden restore writes and back up credential files ([a8c6f07](https://github.com/cedricziel/assistant/commit/a8c6f07430a3f01e10c66d96535b19ddd0609a26))
* **backup:** make restore writes crash-safe and keep modes ([cdccfed](https://github.com/cedricziel/assistant/commit/cdccfede70eec3cc181b8f431fe51c5f9632ee33))
* **core:** keep created_at when replacing an OIDC config ([7bf9977](https://github.com/cedricziel/assistant/commit/7bf9977e73761d0b006dd6f06312e2539f0fe3ea))
* **mcp-server:** keep skill resource reads inside the skill directory ([a583f06](https://github.com/cedricziel/assistant/commit/a583f065a81f54ed7959d1af90d62002a4daf1ec))
* **mcp-server:** keep skill resource reads inside the skill directory ([2cbbb2c](https://github.com/cedricziel/assistant/commit/2cbbb2c84ad3318384d269167baeaf037b7e1841))
* **runtime:** stop the title generator stealing submit_turn replies ([5c100d8](https://github.com/cedricziel/assistant/commit/5c100d8d3545d6b3bfd60beff0eaa469f97e6167))
* **runtime:** stop the title generator stealing submit_turn replies ([667ed19](https://github.com/cedricziel/assistant/commit/667ed198c4ccef26ea2af9627222e6a1e5732b03))
* **storage:** seal the OIDC client secret ([b6b18bc](https://github.com/cedricziel/assistant/commit/b6b18bc2edb551b613a270550c3d5fcd90fb7dcd))
* **web-ui:** keep OIDC issuer URL verbatim ([323c6c3](https://github.com/cedricziel/assistant/commit/323c6c31b2ab0f6c3604668c6ec19aac86c156fb))
* **web-ui:** open the sealed OIDC client secret at discovery ([a1b9d8d](https://github.com/cedricziel/assistant/commit/a1b9d8d73144f7ff695f3de3cd85ad2a65c5866d))
* **web-ui:** scope device-flow password checks to an org ([6ee5cde](https://github.com/cedricziel/assistant/commit/6ee5cde4806856a5050aaf38f357d62c6e393b26))
* **web-ui:** seal the OIDC client secret on save ([83598a6](https://github.com/cedricziel/assistant/commit/83598a6cbbfcfdca4f128899d8a62e6bf2dd6c96))

## [0.2.0](https://github.com/cedricziel/assistant/compare/v0.1.165...v0.2.0) (2026-11-25)


### ⚠ BREAKING CHANGES

* **web-ui:** remove the startup database pool
* **core:** remove config.storage.db_path
* **web-ui:** `--db-path` is removed; use `HOME` to relocate the install root.
* **web-ui:** tighten CSRF checks and cover /login and /logout
* **web-ui:** require the S256 PKCE challenge method on /oauth/authorize
* **web-ui:** fail closed on CORS unless origins are configured
* **storage:** drop local telemetry storage
* **runtime:** emit telemetry over OTLP only

### Features

* **app:** add Integrations to the navigation ([35fed5b](https://github.com/cedricziel/assistant/commit/35fed5b6e8614f7ff9ea6b5091c6fdea5ce6cb2c))
* **app:** add the auth kind badge ([1542fb8](https://github.com/cedricziel/assistant/commit/1542fb8b45ffdd7ed6d32bfa12321d462957822e))
* **app:** add the catalog entry tile ([fe2df28](https://github.com/cedricziel/assistant/commit/fe2df283130cb7181a92eec8af2fdc06d60f93da))
* **app:** add the integrations catalog browser screen ([b553a98](https://github.com/cedricziel/assistant/commit/b553a989928c92e90316505e257d0b46ba91d2a7))
* **app:** add the integrations catalog view model ([73f8d01](https://github.com/cedricziel/assistant/commit/73f8d01010d5fa06fc54c937eebb38c83737a23a))
* **app:** browse the integrations catalog ([8989b50](https://github.com/cedricziel/assistant/commit/8989b5073556cfbad8b48d0c1264d6063a3c0f0e))
* **app:** let the catalog view model clear its filters ([8d8a7ea](https://github.com/cedricziel/assistant/commit/8d8a7ea41737eafbb48af38ccb00faefb6491023))
* **app:** replace the logo with an "ai" monogram ([6251250](https://github.com/cedricziel/assistant/commit/62512505a351c3c0ed01dacf9a09098d0ef31474))
* **app:** replace the logo with an "ai" monogram ([f954087](https://github.com/cedricziel/assistant/commit/f9540877da506160e3c1e7bc643fc283c9ad3a6b))
* **app:** revoke the server session on logout ([6d635d2](https://github.com/cedricziel/assistant/commit/6d635d2cd02e0f76d7d9f98d48881469d467a2cb))
* **app:** send the selected space with every API call ([7d08431](https://github.com/cedricziel/assistant/commit/7d08431b690229df0e8b3f4e005450162f6c5024))
* **app:** send the selected space with every API call, document the selector in the spec ([1e82886](https://github.com/cedricziel/assistant/commit/1e82886e41b1c8525c7139caa75e1165a2529e91))
* **app:** submit the TestFlight build to App Review without rebuilding ([600853b](https://github.com/cedricziel/assistant/commit/600853bc48adc0d8f3570ca60f369437227157cc))
* **auth:** add a dummy password verification for timing equalisation ([7a7ca26](https://github.com/cedricziel/assistant/commit/7a7ca26829559fe55576d43be9ca81155162e411))
* **auth:** re-check session and roles against org.db on every request ([40eaaef](https://github.com/cedricziel/assistant/commit/40eaaef1b5304af8837d476f6667309d7ae494b5))
* **auth:** revoke sessions on logout, password change and user deletion ([2cd40aa](https://github.com/cedricziel/assistant/commit/2cd40aad99ee6de081dc98d1e3f9f6d366778e58))
* **auth:** revoke sessions on logout, password change and user deletion ([b0bf13f](https://github.com/cedricziel/assistant/commit/b0bf13fb4c2ff2c1ae624891c8fd327c917c1451))
* **backup:** archive org configs; ship server.toml and org.toml examples and docs ([0aa1b53](https://github.com/cedricziel/assistant/commit/0aa1b53498bce95b4b56bdadcf4ad870b8d60cc2))
* **backup:** archive server.toml and every org.toml ([07ca930](https://github.com/cedricziel/assistant/commit/07ca930748d9aef7aafbeb966a3f8cab5c085dbc))
* **cli:** register the skill improvement task again ([e9f2e22](https://github.com/cedricziel/assistant/commit/e9f2e220b3b1fb0d0c85465fb9ebf8db22ee2f23))
* **cli:** run the orchestrator service on every space's runtime ([deb0cee](https://github.com/cedricziel/assistant/commit/deb0ceee2a7c80976bdf5984e8b5de58764e2ab5))
* **core:** add [integrations.catalog] config ([13cd15c](https://github.com/cedricziel/assistant/commit/13cd15c53324a4317b9e2aeff8413f1ee3643492))
* **core:** add [permissions.decision_model] config ([65d888c](https://github.com/cedricziel/assistant/commit/65d888c3377040e53c60a0e58ab3666cfddee0f0))
* **core:** add [permissions.limits] config for bash and process ([40af05d](https://github.com/cedricziel/assistant/commit/40af05dfc1cd52f5706a4061963d70594c88bcb1))
* **core:** add AES-256-GCM SecretBox for integration credentials ([38bc897](https://github.com/cedricziel/assistant/commit/38bc8970fcb9cba6a5789acec18f4978586dbcaa))
* **core:** add integration domain model, store traits and in-memory stores ([f172f94](https://github.com/cedricziel/assistant/commit/f172f94f156b78e2ef9e8cd27d6914f660220825))
* **core:** add redacting Secret type and migrate credential fields ([f7baef4](https://github.com/cedricziel/assistant/commit/f7baef4b96f143614a834fd7af5a2600a2d86dd2))
* **core:** add searchable CatalogIndex for the integrations catalog ([ef4c2be](https://github.com/cedricziel/assistant/commit/ef4c2be649024ba3ca403bab0ef03c62d262cb19))
* **core:** add ServerConfig and OrgConfig with per-file loaders ([25db5d4](https://github.com/cedricziel/assistant/commit/25db5d41a564c9cb23d8499f606d45b50f0ac6fa))
* **core:** add tool-permission rule engine and [permissions] config ([3d838ec](https://github.com/cedricziel/assistant/commit/3d838eca2ba77d5c57aea1175a7bc4b0fb46d51b))
* **core:** explain policy denials and expose single-integration assessment ([fcb0668](https://github.com/cedricziel/assistant/commit/fcb066866bd2085af636cf2676b9647079a1474f))
* **core:** normalize integrations.sh catalog entries ([2a13739](https://github.com/cedricziel/assistant/commit/2a13739a05b4a4a257792c258c8b1d3adb9e1bca))
* **core:** resolve a turn's effective integrations from the stores ([dee3770](https://github.com/cedricziel/assistant/commit/dee37706ebd3f95402eff4fd36094a891b5e682a))
* **release:** cut releases as pre-releases and pass notes to TestFlight ([8e579b7](https://github.com/cedricziel/assistant/commit/8e579b776aacc38da616afd22b3e6ef6b4e237b4))
* **release:** format release notes as plain text for TestFlight and the App Store ([dd396a2](https://github.com/cedricziel/assistant/commit/dd396a2092853924e210ad8db22177aef69fe7f3))
* **release:** pre-release to TestFlight, promote to App Review ([da22d4e](https://github.com/cedricziel/assistant/commit/da22d4ee249eb54e4d1578578ca28b87cc59ea99))
* **release:** submit to App Review when a pre-release is promoted ([a449c61](https://github.com/cedricziel/assistant/commit/a449c6197216703de32473ed8471f0554d91eafe))
* **runtime:** add Jev decision-model decider ([95ad3ef](https://github.com/cedricziel/assistant/commit/95ad3ef8679b738a5b35d48cfdc336e3d54c8931))
* **runtime:** add per-space runtimes built lazily and cached ([f42f76e](https://github.com/cedricziel/assistant/commit/f42f76ee0f686224b0e3901cd35392a7b050777f))
* **runtime:** add the Jev decision model to the permission pipeline ([f952688](https://github.com/cedricziel/assistant/commit/f952688c34663d1b9ce024e2f14d93db1b32ebf4))
* **runtime:** apply the /model override to turns ([a0a1d2f](https://github.com/cedricziel/assistant/commit/a0a1d2fe1c8c38d84d283e64e0889f4fd08ec312))
* **runtime:** apply the /model override to turns ([72eb276](https://github.com/cedricziel/assistant/commit/72eb276e2da2a3ef03232802d86cc6dc1b5ac273))
* **runtime:** emit telemetry over OTLP only ([e7d8056](https://github.com/cedricziel/assistant/commit/e7d805635765eb9800ccba3fb9080f87f3d35c17))
* **runtime:** gate tool dispatch with the permission pipeline ([f2e5f49](https://github.com/cedricziel/assistant/commit/f2e5f4970ef628aa7452a9b86db348dd1fc99da1))
* **runtime:** load each space's skills from the install root ([a1cdd06](https://github.com/cedricziel/assistant/commit/a1cdd06b59d60241a5dfb7b799d966d3c608f337))
* **runtime:** load LLM and settings from each space's org ([3554a46](https://github.com/cedricziel/assistant/commit/3554a46ef1936ee172b969ee00dcfe3b3ef76ab2))
* **runtime:** record skill executions and revive skill self-improvement ([1ca5b54](https://github.com/cedricziel/assistant/commit/1ca5b54928006726219c58baf9fba02b92ab69f9))
* **runtime:** record skill executions and serve stats from them ([9beb373](https://github.com/cedricziel/assistant/commit/9beb373ebb391baabd3e393cf83634b53bd9f60f))
* **runtime:** supervise per-space background tasks ([ed4b3d4](https://github.com/cedricziel/assistant/commit/ed4b3d48cdbe08b56d9465df26b5d1f543714578))
* **runtime:** wire the decision model into the permission policy ([4ef4a84](https://github.com/cedricziel/assistant/commit/4ef4a842be17a436467e7357f33e7ed089030a14))
* **storage:** add a per-user token version ([a6efeb0](https://github.com/cedricziel/assistant/commit/a6efeb0814073a4011b5a8b0dac0a05f384c57ba))
* **storage:** add a topic-scoping message bus decorator ([8323636](https://github.com/cedricziel/assistant/commit/832363637555da8f4abd00b9d0041d723c095b69))
* **storage:** add encrypted integration storage ([ed08f6e](https://github.com/cedricziel/assistant/commit/ed08f6ee8b3602e1fc41ea64ae1596c86ab3bd16))
* **storage:** add org.db migration for scoped integrations ([359453f](https://github.com/cedricziel/assistant/commit/359453f3c7bcc5d9935b7be9280adc856ea51b27))
* **storage:** add SQLite integration and credential stores ([93e02cd](https://github.com/cedricziel/assistant/commit/93e02cdc19ae7b8269d68d3b20b3b860daed6af6))
* **storage:** add update_if_unchanged for optimistic integration updates ([739c06b](https://github.com/cedricziel/assistant/commit/739c06b44696744aba6aacac92b2ddadc6639cbb))
* **storage:** cache per-space StorageLayer pools in OrgPoolFactory ([078f3da](https://github.com/cedricziel/assistant/commit/078f3da5eb2165da3863160e45bd8b11e0a3b298))
* **storage:** preload a StorageLayer for a space in OrgPoolFactory ([d8f4de2](https://github.com/cedricziel/assistant/commit/d8f4de2e5945b98279209633a378fbe55f73d564))
* **tool-executor:** cap bash and process resource use ([6bd43b5](https://github.com/cedricziel/assistant/commit/6bd43b536abb3ca4818b3ab74dea51859636e5fa))
* **tool-executor:** confine file tools to workspace roots ([5b0d2bd](https://github.com/cedricziel/assistant/commit/5b0d2bd5bead23569be1ad92d994194559bbb3b0))
* **web-ui:** add per-space pool cache and SpaceCtx extractor ([52afc4e](https://github.com/cedricziel/assistant/commit/52afc4e36cfc4af47732e1311dac0772cd7d6597))
* **web-ui:** add SpaceCtx extractor for per-request space resolution ([3b3bb93](https://github.com/cedricziel/assistant/commit/3b3bb93365bc2a328a836247e0ce94ef4dc55bd5))
* **web-ui:** create template personas in the requested space ([79602b5](https://github.com/cedricziel/assistant/commit/79602b575c982e3db9b69f8e4e3438ac5eefb330))
* **web-ui:** document the catalog routes in openapi.json ([d961cc3](https://github.com/cedricziel/assistant/commit/d961cc30fdd032902188cf9708a2e68c4c97287d))
* **web-ui:** document the integration management routes in OpenAPI ([92a532d](https://github.com/cedricziel/assistant/commit/92a532da92fadc372ad9eaf15727fb977ff00290))
* **web-ui:** document the X-Space-Id selector and the slug-scoped webhook URL ([abd37ef](https://github.com/cedricziel/assistant/commit/abd37ef9d44d94d23306abbb637a8f6038dc65ce))
* **web-ui:** manage scoped integrations and org policy ([84d95b4](https://github.com/cedricziel/assistant/commit/84d95b4a1af889e3a3f95647ad80092a66c557b7))
* **web-ui:** manage scoped integrations, org policy and space availability ([07db080](https://github.com/cedricziel/assistant/commit/07db080e9ba7236ef1617e206d0f06945faf6de5))
* **web-ui:** propose multi-tenant data plane and add isolation harness ([010292c](https://github.com/cedricziel/assistant/commit/010292ce1fa67bd95f1b5aee40b4f3da07bf1270))
* **web-ui:** rate limit credential endpoints and lock out accounts ([2bbb29a](https://github.com/cedricziel/assistant/commit/2bbb29aa085a3b0f4cc0117768b74a305971b20b))
* **web-ui:** rate limit credential endpoints and lock out accounts ([d8374bb](https://github.com/cedricziel/assistant/commit/d8374bbfcaab78c5ce7cd33b69d316b89ad572bc))
* **web-ui:** remove the --db-path override and the path-derived startup database ([6275af6](https://github.com/cedricziel/assistant/commit/6275af66bfe890844825fe6fe67b58f4d8656d1a))
* **web-ui:** remove the startup database pool ([88928e2](https://github.com/cedricziel/assistant/commit/88928e2398986327a2b6b31713cfb4fdb1b62466))
* **web-ui:** resolve a space's storage from org and space slugs ([8135240](https://github.com/cedricziel/assistant/commit/8135240e250d6ccfbbb2e6ca4adcda939278213e))
* **web-ui:** run each space's workflows on that space's runtime ([2b375e2](https://github.com/cedricziel/assistant/commit/2b375e2e5921b13c13b9124038d9c4c2b2cf26e6))
* **web-ui:** run turns on the runtime of the caller's space ([7f8d332](https://github.com/cedricziel/assistant/commit/7f8d33225826bdb1cd18e7fc31b0a45f2140e357))
* **web-ui:** scope A2A routes to the caller's space and enforce roles ([e0b1712](https://github.com/cedricziel/assistant/commit/e0b1712ebff550c6116fc16002a9976ddbcbc797))
* **web-ui:** scope conversation and message routes to the caller's space and owner ([4d600ba](https://github.com/cedricziel/assistant/commit/4d600baf267ab5a043c94870ec8a1403e673389a))
* **web-ui:** scope persona routes to the caller's space and enforce roles ([4fbc7ef](https://github.com/cedricziel/assistant/commit/4fbc7ef306d07bd91337a504284f85df46489b68))
* **web-ui:** scope skill routes to the caller's space and enforce roles ([adfc4ef](https://github.com/cedricziel/assistant/commit/adfc4ef93915dede3c034228f29eddde8ded8dd7))
* **web-ui:** scope turn, attachment, audio, command, capability and push routes to the caller's space ([ef1c2ae](https://github.com/cedricziel/assistant/commit/ef1c2ae8a4487826838dda5118d18d5cc557734e))
* **web-ui:** scope webhook and workflow routes to the space and enforce roles ([7e82a10](https://github.com/cedricziel/assistant/commit/7e82a10b1d119a3d870e7aafdd88a8a8f165bac7))
* **web-ui:** seed the default org and space on startup ([059e023](https://github.com/cedricziel/assistant/commit/059e023d62ef46aa4b665ef1a68d997e2a271a4d))
* **web-ui:** serve the integrations catalog under /api/integrations/catalog ([1281b40](https://github.com/cedricziel/assistant/commit/1281b40d6be5571d455b26c8c16d51d0a4d430e8))
* **web-ui:** sync and serve the integrations.sh catalog ([cab256c](https://github.com/cedricziel/assistant/commit/cab256ccf8403655084c9b26a756b24992cf8474))
* **web-ui:** sync the integrations catalog to a disk cache ([879261b](https://github.com/cedricziel/assistant/commit/879261b1720f9dd1543a75ed5773f96b8bf0e95d))


### Bug Fixes

* **app:** harden the catalog view model against races and raw errors ([ca191d3](https://github.com/cedricziel/assistant/commit/ca191d35499889bde372f606bdb78f4e7bdfbd13))
* **app:** improve badge contrast and align the catalog list ([43ef747](https://github.com/cedricziel/assistant/commit/43ef74741569605205a2e8ddc70e72a30ea53f60))
* **app:** keep a dry run from pulling back a version in review ([f252778](https://github.com/cedricziel/assistant/commit/f2527787b2acd4b26ead2b40ae554378ccabe9c5))
* **app:** reword comment that tripped the raw-colours guard ([eadabc3](https://github.com/cedricziel/assistant/commit/eadabc3776aaf5452206b38e6e73be62f05b76f7))
* **app:** reword comment that tripped the raw-colours guard ([c929a45](https://github.com/cedricziel/assistant/commit/c929a45ce0096ff8f833c7682744ccdc908b2ba9))
* **app:** share one stream event handler across text, voice and replay paths ([806d853](https://github.com/cedricziel/assistant/commit/806d85331203198c6b6f865c3e3ee8f31521fe56))
* **app:** show a short reason when the catalog fails to load ([0a055d7](https://github.com/cedricziel/assistant/commit/0a055d7f601cf7d301a1347258adeb6ed1a7595f))
* **auth:** compare PKCE verifiers and the legacy token in constant time ([038ccb5](https://github.com/cedricziel/assistant/commit/038ccb5fbaf9e9d3be868737839596f6a8848668))
* **backup:** skip SQLite -wal/-shm files that vanish during backup ([1a38edf](https://github.com/cedricziel/assistant/commit/1a38edfa8b6cb1a490f52a1c5544e65d3cc77549))
* **build:** drop nonexistent cargo features from Makefile run targets ([b067c02](https://github.com/cedricziel/assistant/commit/b067c02c82b312ba01580bee3adfc58a7d811c9c))
* **build:** repair Makefile interface run targets ([e84b2a8](https://github.com/cedricziel/assistant/commit/e84b2a8ee7a942f8c1ad1346beabc7d6a0e6e5c7))
* **cli:** handle fallible sysinfo System construction ([b856045](https://github.com/cedricziel/assistant/commit/b856045e7f92654f110da10a2d60eb136f2dc533))
* **cli:** match reedline 0.53's CtrlC tuple variant ([7b75b19](https://github.com/cedricziel/assistant/commit/7b75b1964aba4d23dbd58697a70a30e565f7aa2e))
* **core:** create the secrets key atomically and make credential AAD unambiguous ([d1f714c](https://github.com/cedricziel/assistant/commit/d1f714c3c39c672acdbbcd0ab5c1970b641c8c49))
* **core:** fail closed on symlink-budget exhaustion and hide outside glob errors ([0a37f64](https://github.com/cedricziel/assistant/commit/0a37f64c981b2bde79a94eb4ca304c9b95974d40))
* **core:** report credentials sealed under another key as auth_expired ([3b26164](https://github.com/cedricziel/assistant/commit/3b2616409d37403f57f2d0f8c712b4ab529b0246))
* **core:** skip catalog URLs that carry credentials or a fragment ([26bbbdd](https://github.com/cedricziel/assistant/commit/26bbbdd26c5b493e3321c7bee1b985a2d2049f2b))
* **core:** validate catalog connect URLs, header names and non-ASCII case ([1882063](https://github.com/cedricziel/assistant/commit/18820637644bd17e7ca9f34ef5b75773bb84488a))
* **deps:** bump zip to 9.0.5 and pin the alpine base image ([3c4e693](https://github.com/cedricziel/assistant/commit/3c4e693887e890ebc196e023492fbb2b4739baee))
* **deps:** bump zip to 9.0.5 for zip-cloaking advisory ([f368bfe](https://github.com/cedricziel/assistant/commit/f368bfe7fdfa85951d8eed493d29325337f95964))
* **interfaces:** bound pending-reaction and seeded-thread maps ([d7b5f26](https://github.com/cedricziel/assistant/commit/d7b5f267ec2df1ef79317717b145386755b6c599))
* **interfaces:** reject replayed Nextcloud webhooks and surface serve failures ([e6e885d](https://github.com/cedricziel/assistant/commit/e6e885da586af95618d8c7b86548495edb60edbf))
* **llm-provider:** adapt to async-openai 0.43 Responses types ([c81be9f](https://github.com/cedricziel/assistant/commit/c81be9f4331d0e39d0611aad31eb930866737842))
* **llm-provider:** match transient status codes as whole tokens ([c348f20](https://github.com/cedricziel/assistant/commit/c348f208d6a68bba0904d69b7f441386608433dd))
* **llm-provider:** match transient status codes as whole tokens ([5e3fba2](https://github.com/cedricziel/assistant/commit/5e3fba2d915b51a156907525ac017858d46ea57a))
* **mcp-client:** include the server's error in failed tool-call output ([e528116](https://github.com/cedricziel/assistant/commit/e5281167fe7ae6abc950528060d48990f10141a3))
* **mcp-server:** run MCP tool calls through the permission policy ([ef73aa2](https://github.com/cedricziel/assistant/commit/ef73aa23999efb036775f624be05fcc2ff74d8f7))
* **mcp-server:** run MCP tool calls through the permission policy ([0962585](https://github.com/cedricziel/assistant/commit/0962585a8f1494fbfb6a6c0d626480039d761ed5))
* **release:** publish every release as a pre-release, including 1.0.0 and later ([aca431c](https://github.com/cedricziel/assistant/commit/aca431caebbfa1fa640171299a59cad7f6085c69))
* **runtime:** keep the active skill in per-turn state ([e801867](https://github.com/cedricziel/assistant/commit/e8018673d1bf0a617c3e45dd1a47a0a1ab26e1b5))
* **storage:** allow overriding the user skills dir; isolate skills API tests ([f3c947a](https://github.com/cedricziel/assistant/commit/f3c947afc42af842a552e126c57eca74ea74c488))
* **storage:** count deliveries and honour nack delay in SQLite bus ([112e939](https://github.com/cedricziel/assistant/commit/112e9395159be84f4873587789027f29443dd60b))
* **storage:** count deliveries and honour nack delay in SQLite bus ([28056bb](https://github.com/cedricziel/assistant/commit/28056bb51ff408bbb2403f50cee9d91459c91d1a))
* **storage:** protect credentials when an integration's connect_url changes ([757ff24](https://github.com/cedricziel/assistant/commit/757ff2432fa61badc387d3396d16cc2e8407b68f))
* **tool-executor:** report the final URL after web-fetch redirects ([05ddc9d](https://github.com/cedricziel/assistant/commit/05ddc9d532495a18e87230679d794670f9344868))
* **tool-executor:** skip bash attachments whose path exhausts the symlink budget ([40d082a](https://github.com/cedricziel/assistant/commit/40d082a435873c7ee4dffaef258493befd29c6d5))
* **web-ui:** fail closed on CORS unless origins are configured ([7d28dc4](https://github.com/cedricziel/assistant/commit/7d28dc44ad81008882dae5e4d3d0354671a30af0))
* **web-ui:** give each catalog cache write its own temp file ([94bf2c7](https://github.com/cedricziel/assistant/commit/94bf2c7cc004e4fb6e6d94870b9aff2e350e3d37))
* **web-ui:** keep catalog cache validators tied to their body and source ([cfd7576](https://github.com/cedricziel/assistant/commit/cfd7576ff1485cebf93e80e9d39f74beabb9b4b3))
* **web-ui:** list org integrations per space, trim names and reject URL credentials ([5146a2a](https://github.com/cedricziel/assistant/commit/5146a2a63280af39146a97a72ccd5e8c57b52ac2))
* **web-ui:** make integration writes safe against races and probing ([cb53cbd](https://github.com/cedricziel/assistant/commit/cb53cbd1ea81f37b8adc83a0e5ff49d63ff566b6))
* **web-ui:** read the catalog source from server.toml after the config split ([5662fc0](https://github.com/cedricziel/assistant/commit/5662fc098333ff0808cc9e88d39a8b7ded95a05c))
* **web-ui:** reject quick-message persona the orchestrator does not serve ([99da175](https://github.com/cedricziel/assistant/commit/99da175391087e1f7bda07acad3b38cc0861031a))
* **web-ui:** reject quick-message persona the orchestrator does not serve ([08664b1](https://github.com/cedricziel/assistant/commit/08664b16a6d4711907c3cbab56e9a6e5ae4e7d25))
* **web-ui:** require the S256 PKCE challenge method on /oauth/authorize ([abc6cf4](https://github.com/cedricziel/assistant/commit/abc6cf406e785f557ee1c3dd0ce674ec386ee61b))
* **web-ui:** stamp integrations from an injected clock ([a99fcf4](https://github.com/cedricziel/assistant/commit/a99fcf41168869e2d6a7ac52b02b79be80df60b5))
* **web-ui:** tighten CSRF checks and cover /login and /logout ([07cc363](https://github.com/cedricziel/assistant/commit/07cc363d965810033649dcf9619ea843e7e554b9))
* **web-ui:** tolerate vanishing SQLite side files in backup and deflake tests ([56c51b8](https://github.com/cedricziel/assistant/commit/56c51b8eb8d54185f51c8f8541f8c3f3086c8f2b))
* **web-ui:** treat empty catalog filters as absent and document the real 401 ([29935a3](https://github.com/cedricziel/assistant/commit/29935a374ac81709a4011c5209adb70a3318cb90))
* **workflow:** import Uuid only in traverse tests ([c0f4087](https://github.com/cedricziel/assistant/commit/c0f40877d9b1c52bb5e409cfc37725cf55da9b8d))


### Performance Improvements

* **build:** trim dev debuginfo to line tables ([44f72db](https://github.com/cedricziel/assistant/commit/44f72dbed0b7ad6db9dca896e8b97c0f75b0130e))
* **build:** trim dev debuginfo to line tables ([d3aaea6](https://github.com/cedricziel/assistant/commit/d3aaea65ed5c7c9b1c7c4623e753cb23f76dcff5))
* **deps:** drop unused sqlx migrate and macros features ([bee7a95](https://github.com/cedricziel/assistant/commit/bee7a95395134e58678d53c448ee0ef2c8119389))
* **deps:** drop unused sqlx migrate and macros features ([113694d](https://github.com/cedricziel/assistant/commit/113694d7ceab9f6b9d54f5f9cf12762f2a001c16))
* **web-ui:** never run flutter from build.rs ([ba83693](https://github.com/cedricziel/assistant/commit/ba83693574f1f2f1415dea26cc9f0bf850d09be2))
* **web-ui:** never run flutter from build.rs ([de50453](https://github.com/cedricziel/assistant/commit/de504536331bf16ffb1f66d3b1acc95b8a83c92f))


### Code Refactoring

* **core:** remove config.storage.db_path ([b73a94f](https://github.com/cedricziel/assistant/commit/b73a94f3d4609325e300d730f0819e17923601f9))
* **storage:** drop local telemetry storage ([31cb95f](https://github.com/cedricziel/assistant/commit/31cb95fcfe262379e02dc5d6e9c18546ea9b7bf2))

## [0.1.165](https://github.com/cedricziel/assistant/compare/v0.1.164...v0.1.165) (2026-05-25)


### Features

* **runtime:** event-projection layer + inbound auth spine (Phase 0) ([#909](https://github.com/cedricziel/assistant/issues/909)) ([448f0d8](https://github.com/cedricziel/assistant/commit/448f0d88bd54ddd39917aa80276b4ec6a4ccc6e4))
* wire A2A to the Orchestrator + persist tasks (Phase 1) ([#911](https://github.com/cedricziel/assistant/issues/911)) ([992427e](https://github.com/cedricziel/assistant/commit/992427e50f4bbe562ecb0f82becf8ca2401ed6fe))

## [0.1.164](https://github.com/cedricziel/assistant/compare/v0.1.163...v0.1.164) (2026-05-22)


### Features

* **ci:** promote assistant-bus-nats past 80% floor (Phase 11) ([#899](https://github.com/cedricziel/assistant/issues/899)) ([df2eec0](https://github.com/cedricziel/assistant/commit/df2eec05cbd13c37df940c257ac912332b0cfb76))
* **ci:** promote assistant-interfaces past 80% floor (Phase 11) ([#896](https://github.com/cedricziel/assistant/issues/896)) ([05db24c](https://github.com/cedricziel/assistant/commit/05db24c21b40a870243ceecd6e644fe288d2f96f))

## [0.1.163](https://github.com/cedricziel/assistant/compare/v0.1.162...v0.1.163) (2026-05-20)


### Features

* **ci:** promote opentelemetry-exporter-iceberg past 80% floor (Phase 11) ([#894](https://github.com/cedricziel/assistant/issues/894)) ([c5d0ab3](https://github.com/cedricziel/assistant/commit/c5d0ab35b8db7b5f4e5880a570c9af05548a22e4))
* **ci:** promote opentelemetry-exporter-sqlite past 80% floor (Phase 11) ([#895](https://github.com/cedricziel/assistant/issues/895)) ([7f5a142](https://github.com/cedricziel/assistant/commit/7f5a1422794834f1002c54949a2dd8e73f04866f))
* **ci:** promote web-ui past 80% floor (Phase 11) ([#887](https://github.com/cedricziel/assistant/issues/887)) ([d1f02df](https://github.com/cedricziel/assistant/commit/d1f02dfc73b44b28d8c0bcffa0cbe7d9a3cf7597))

## [0.1.162](https://github.com/cedricziel/assistant/compare/v0.1.161...v0.1.162) (2026-05-19)


### Features

* **ci:** promote llm-provider past 80% floor + runtime backfill (Phase 11) ([#883](https://github.com/cedricziel/assistant/issues/883)) ([d376ead](https://github.com/cedricziel/assistant/commit/d376eadefc42e52014a84818b8bc70181768caea))
* **ci:** promote mcp-server past 80% floor (Phase 11) ([#881](https://github.com/cedricziel/assistant/issues/881)) ([112259e](https://github.com/cedricziel/assistant/commit/112259e1f839cdbdf8ae5cc858c73de5f2a00a87))
* **ci:** promote runtime past 80% floor (Phase 11) ([#886](https://github.com/cedricziel/assistant/issues/886)) ([f12f005](https://github.com/cedricziel/assistant/commit/f12f005dbc6d3af0244e59ee4ffd8d7d4696880f))
* **ci:** promote skills past 80% floor (Phase 11) ([#880](https://github.com/cedricziel/assistant/issues/880)) ([69edeac](https://github.com/cedricziel/assistant/commit/69edeac377fd6d690df8dd9f78b8abe544324a44))
* **ci:** promote tool-executor + transcription past 80% floor (Phase 11) ([#879](https://github.com/cedricziel/assistant/issues/879)) ([ffe8ce8](https://github.com/cedricziel/assistant/commit/ffe8ce8cb1053cf8cbdc019f831a7e81b2ac16bd))

## [0.1.161](https://github.com/cedricziel/assistant/compare/v0.1.160...v0.1.161) (2026-05-19)


### Features

* **app:** Phase A — currentTurnStatus derived state for in-flight progress ([#822](https://github.com/cedricziel/assistant/issues/822)) ([381e554](https://github.com/cedricziel/assistant/commit/381e554e9b257fc179a342290d48f4cbb26cf14a))
* **app:** Phase B — TurnProgressCard widget above the chat composer ([#826](https://github.com/cedricziel/assistant/issues/826)) ([b900cf6](https://github.com/cedricziel/assistant/commit/b900cf64c6de058dd6dd7bacbe4c494002f6c820))
* **app:** Phase C — visible queued ghost bubbles + removeFromQueue ([#828](https://github.com/cedricziel/assistant/issues/828)) ([8a1b633](https://github.com/cedricziel/assistant/commit/8a1b633e79c587ffb2f7f0dc37fd09391b4b1060))
* **app:** Phase D — reconnect banner during attemptReconnect ([#831](https://github.com/cedricziel/assistant/issues/831)) ([fe6aa5b](https://github.com/cedricziel/assistant/commit/fe6aa5b8b96a0fd2be4a5c828736d0fbc9d409d8))
* **app:** route initial-stall watchdog through turn-status probe ([#842](https://github.com/cedricziel/assistant/issues/842)) ([3fe4bde](https://github.com/cedricziel/assistant/commit/3fe4bdeb6054e5381990d4695221e48ff6221c58))
* **auth:** inject Clock into JwtManager, DeviceCodeManager, OAuth2Server ([#827](https://github.com/cedricziel/assistant/issues/827)) ([19a3865](https://github.com/cedricziel/assistant/commit/19a3865b79e0cdbdb744b66c4112b6942fe31998))
* **ci:** add cargo-llvm-cov coverage measurement (report-only) ([#821](https://github.com/cedricziel/assistant/issues/821)) ([ff4199e](https://github.com/cedricziel/assistant/commit/ff4199e0a94463ae64f247e988cb07cd3d36a3dc))
* **ci:** flip coverage gate to enforcing for 7 crates (Phase 11) ([#877](https://github.com/cedricziel/assistant/issues/877)) ([adeea27](https://github.com/cedricziel/assistant/commit/adeea27ff03ece6408164516f5849f72b90724d4))
* **core,tool-executor,storage:** add ToolDispatcher + SkillCatalog trait facades (Phase 7.1-7.5 partial) ([#873](https://github.com/cedricziel/assistant/issues/873)) ([802fd77](https://github.com/cedricziel/assistant/commit/802fd77fff7ced8edc2ea64e1f5c9304bfa03f79))
* **core:** add Clock trait + SystemClock + FakeClock ([#825](https://github.com/cedricziel/assistant/issues/825)) ([7e5f071](https://github.com/cedricziel/assistant/commit/7e5f07135ab20ea1aed0e25e8baee3288c456730))
* **llm-provider:** add ScriptedLlmProvider (Phase 5.H) ([#871](https://github.com/cedricziel/assistant/issues/871)) ([fcb63df](https://github.com/cedricziel/assistant/commit/fcb63dfbcd3989dfd79092b5b9ebcfdd3a38e7bc))
* **runtime,mcp-server:** OrchestrationEngine trait + mcp-server dispatch tests (Phase 7 part 2) ([#874](https://github.com/cedricziel/assistant/issues/874)) ([dc2ea6c](https://github.com/cedricziel/assistant/commit/dc2ea6c68fd8d88b2eab4c716beef943abd5bf63))
* **runtime:** cancel_turn surface + caller-supplied request_id ([#850](https://github.com/cedricziel/assistant/issues/850)) ([74ba3a2](https://github.com/cedricziel/assistant/commit/74ba3a292e2fdf3ec284f32364d2a3c7acd5fd37))
* **runtime:** inject Clock into Orchestrator ([#829](https://github.com/cedricziel/assistant/issues/829)) ([74c1dd6](https://github.com/cedricziel/assistant/commit/74c1dd6882dddb82150909479fc74d7b5490f3e9))
* **storage:** add InMemoryMessageBus (Phase 5.G) ([#870](https://github.com/cedricziel/assistant/issues/870)) ([f30dc5b](https://github.com/cedricziel/assistant/commit/f30dc5b897103b041f626185016a5d7ad14e89c8))
* **test-support:** scaffold assistant-test-support composition crate ([#824](https://github.com/cedricziel/assistant/issues/824)) ([4d45b56](https://github.com/cedricziel/assistant/commit/4d45b562cde96f21a37c1fbf5595d3618697ffc2))
* **test-support:** wire FixtureBuilder to in-memory fakes (Phase 5.I) ([#872](https://github.com/cedricziel/assistant/issues/872)) ([0204abe](https://github.com/cedricziel/assistant/commit/0204abec0cd2c480137bc6ab2964e7fa379bafa5))
* **web-ui:** GET turn status endpoint for stall probing ([#836](https://github.com/cedricziel/assistant/issues/836)) ([320d8c0](https://github.com/cedricziel/assistant/commit/320d8c07e662ebd790f5a0cafde4deff69390de6))
* **web-ui:** inject reqwest::Client into PushDispatcher (Phase 4.4) ([#838](https://github.com/cedricziel/assistant/issues/838)) ([315ab35](https://github.com/cedricziel/assistant/commit/315ab353ddcd4a98a1ec7bd4918cbc95c7cfad2c))
* **web-ui:** POST /turns/{turn_id}/cancel + propagate cancellation through SSE ([#853](https://github.com/cedricziel/assistant/issues/853)) ([198b9c0](https://github.com/cedricziel/assistant/commit/198b9c0e26fb0300a5874e027fadc3e08d3f9c0a))
* **workflow-http:** inject reqwest::Client + add wiremock test suite (Phase 4.1-4.3) ([#837](https://github.com/cedricziel/assistant/issues/837)) ([4494ac4](https://github.com/cedricziel/assistant/commit/4494ac41daf38c7a654ceacc16f56aecd2358f5f))
* **workspace:** add workspace_clock_lint enforcement (Phase 3.11) ([#835](https://github.com/cedricziel/assistant/issues/835)) ([ff75291](https://github.com/cedricziel/assistant/commit/ff75291bd1012cdc4be7c90bf685aff9675d376e))
* **workspace:** add workspace_http_client_lint (Phase 4.9) ([#839](https://github.com/cedricziel/assistant/issues/839)) ([f4a50c9](https://github.com/cedricziel/assistant/commit/f4a50c9788c4754994c463db248ae702da774264))
* **workspace:** inject Clock into bus-nats, storage stores, llm-provider ([#830](https://github.com/cedricziel/assistant/issues/830)) ([07cd8bd](https://github.com/cedricziel/assistant/commit/07cd8bdbd637148a7085b9304d899f16e42f29c6))
* **workspace:** inject Clock into stragglers (backup, core, workflow, otel, tool-executor, interface-cli) ([#832](https://github.com/cedricziel/assistant/issues/832)) ([60eb212](https://github.com/cedricziel/assistant/commit/60eb2120971bf96dbdffba64792d84468441476d))
* **workspace:** inject Clock into web-ui + interfaces (Phase 3.10c) ([#834](https://github.com/cedricziel/assistant/issues/834)) ([8760f9d](https://github.com/cedricziel/assistant/commit/8760f9dff27f774a2d2d9095782619acfde0e260))


### Bug Fixes

* **app:** suppress onReorder deprecation lint for Flutter 3.44 ([#884](https://github.com/cedricziel/assistant/issues/884)) ([c41fc7a](https://github.com/cedricziel/assistant/commit/c41fc7a79deec86b6d4d2d527b5b5a682472b223))
* **storage,web-ui:** test-compilation breakage from Phase 5 store extractions ([#856](https://github.com/cedricziel/assistant/issues/856)) ([3c79eb1](https://github.com/cedricziel/assistant/commit/3c79eb17eec216583fd592f92e481effbd0926bf))
* **storage:** rename InMemoryState → MemoryState ([#844](https://github.com/cedricziel/assistant/issues/844)) ([b28573d](https://github.com/cedricziel/assistant/commit/b28573dd135f6fbff91495a868a99f0778448abb))
* **storage:** rename remaining InMemory* private state structs ([#861](https://github.com/cedricziel/assistant/issues/861)) ([a8a4c68](https://github.com/cedricziel/assistant/commit/a8a4c68337c7bc0a86f96c04f0488afc5b3e2f81))

## [0.1.160](https://github.com/cedricziel/assistant/compare/v0.1.159...v0.1.160) (2026-05-17)


### Bug Fixes

* **app:** salvage PR [#809](https://github.com/cedricziel/assistant/issues/809) fix (2) + (3), pin TimeoutException + slow-stream contract ([#818](https://github.com/cedricziel/assistant/issues/818)) ([269dd32](https://github.com/cedricziel/assistant/commit/269dd32d7e26e7857121db8273531fe69f0ac244))

## [0.1.159](https://github.com/cedricziel/assistant/compare/v0.1.158...v0.1.159) (2026-05-17)


### Features

* **app:** migrate chat_screen onto barrel + Adaptive wrappers ([#813](https://github.com/cedricziel/assistant/issues/813)) ([7c12fbc](https://github.com/cedricziel/assistant/commit/7c12fbc9df5f628bd15509b7e4cdd0240842755d))
* **app:** migrate context_switcher_screen onto barrel + AdaptiveScaffold ([#810](https://github.com/cedricziel/assistant/issues/810)) ([f5884b2](https://github.com/cedricziel/assistant/commit/f5884b2f0366983a81b95ab706cbb75f9bcb243f))
* **app:** migrate settings_screen onto barrel + Adaptive wrappers ([#812](https://github.com/cedricziel/assistant/issues/812)) ([c7a60aa](https://github.com/cedricziel/assistant/commit/c7a60aa0aa5b0e3a39a9de84f3cd280138da76a1))
* **app:** Phase 4 — façade-import lint via shell-script gate ([#814](https://github.com/cedricziel/assistant/issues/814)) ([c316051](https://github.com/cedricziel/assistant/commit/c316051c1c3c6dd3ff6a6773d66987b826bcd6fb))

## [0.1.158](https://github.com/cedricziel/assistant/compare/v0.1.157...v0.1.158) (2026-05-17)


### Features

* **app:** migrate agents_screen onto AdaptiveSliverNavBar + barrel ([#801](https://github.com/cedricziel/assistant/issues/801)) ([853d9f8](https://github.com/cedricziel/assistant/commit/853d9f898af974f573479d59a72074b1c86e54a1))
* **app:** migrate analytics_screen onto AdaptiveSliverNavBar + barrel ([#807](https://github.com/cedricziel/assistant/issues/807)) ([9d34214](https://github.com/cedricziel/assistant/commit/9d3421491eb34e870a6f4c2715ad1d5f8c102934))
* **app:** migrate personas_screen + extend AdaptiveTextField with prefix ([#804](https://github.com/cedricziel/assistant/issues/804)) ([49f9e5a](https://github.com/cedricziel/assistant/commit/49f9e5a30df20e45b685fae6f61d293558706999))
* **app:** migrate skills_screen onto AdaptiveSliverNavBar + barrel ([#805](https://github.com/cedricziel/assistant/issues/805)) ([f063408](https://github.com/cedricziel/assistant/commit/f0634083b3c3fd1623ee2de470e6bb73324eca1c))
* **app:** migrate webhooks_screen onto AdaptiveSliverNavBar + barrel ([#806](https://github.com/cedricziel/assistant/issues/806)) ([4394c6f](https://github.com/cedricziel/assistant/commit/4394c6fb7f76f244f852875ee06f237d4efa3bfb))
* **app:** migrate workflows_screen onto AdaptiveSliverNavBar + barrel ([#803](https://github.com/cedricziel/assistant/issues/803)) ([839f2da](https://github.com/cedricziel/assistant/commit/839f2dac7c337d9797b1abe223f703dc18dc3be4))

## [0.1.157](https://github.com/cedricziel/assistant/compare/v0.1.156...v0.1.157) (2026-05-16)


### Features

* **app:** add façade barrel re-export shim (Option C) ([#797](https://github.com/cedricziel/assistant/issues/797)) ([876f6f8](https://github.com/cedricziel/assistant/commit/876f6f8ed2e9f4ce59ac8f74d967c67731eef994))
* **app:** adopt fresh_dio for proactive OAuth token refresh ([#790](https://github.com/cedricziel/assistant/issues/790)) ([b0a5a64](https://github.com/cedricziel/assistant/commit/b0a5a647f6424aef5728728b3867862bd181ccd7))
* **app:** Phase 1 — adaptive UI consolidation façade wrappers ([#789](https://github.com/cedricziel/assistant/issues/789)) ([6927549](https://github.com/cedricziel/assistant/commit/69275494f1a85b71f694168fbdc9a9ba99c3bd94))

## [0.1.156](https://github.com/cedricziel/assistant/compare/v0.1.155...v0.1.156) (2026-05-16)


### Bug Fixes

* **app:** conditional import for native HTTP adapter to unbreak web build ([#772](https://github.com/cedricziel/assistant/issues/772)) ([cf69c78](https://github.com/cedricziel/assistant/commit/cf69c78b9ac7f965c6de339e337e559b0ee79fdb))
* **app:** fall back to conversation fetch when SSE stream stalls ([#760](https://github.com/cedricziel/assistant/issues/760)) ([ee2c91b](https://github.com/cedricziel/assistant/commit/ee2c91bbfd26ec9a033de42567a12705cdd06dec))
* **app:** iOS streaming follow-ups — native HTTP adapter + voice path watchdog ([#766](https://github.com/cedricziel/assistant/issues/766)) ([54330a8](https://github.com/cedricziel/assistant/commit/54330a8c3cee72ab8671ef30a3fdb6e9b9945c92))

## [0.1.155](https://github.com/cedricziel/assistant/compare/v0.1.154...v0.1.155) (2026-05-16)


### Features

* **cli:** unified diff view in /review command ([#734](https://github.com/cedricziel/assistant/issues/734)) ([8677be9](https://github.com/cedricziel/assistant/commit/8677be9ef9e95abb038915bdc3727734db5dd4e0)), closes [#7](https://github.com/cedricziel/assistant/issues/7)
* **llm:** batched embed_batch() on LlmProvider; Ollama native batching ([#736](https://github.com/cedricziel/assistant/issues/736)) ([86bda03](https://github.com/cedricziel/assistant/commit/86bda0309e6490eb4d5f21f79e6a1d9e5c9463d3))


### Bug Fixes

* **bus-nats:** sanitize consumer names; fix title-generator claim spam ([#737](https://github.com/cedricziel/assistant/issues/737)) ([5aa976d](https://github.com/cedricziel/assistant/commit/5aa976d0c56eee7a50e5ecdeaabb2e30aca96b3f))

## [0.1.154](https://github.com/cedricziel/assistant/compare/v0.1.153...v0.1.154) (2026-05-16)


### Bug Fixes

* **web-ui:** stop spawning runtime workers; orchestrator owns the pool ([#730](https://github.com/cedricziel/assistant/issues/730)) ([74325c8](https://github.com/cedricziel/assistant/commit/74325c88d76b153a9833e61a758ca827d25fc5b9))

## [0.1.153](https://github.com/cedricziel/assistant/compare/v0.1.152...v0.1.153) (2026-05-16)


### Bug Fixes

* **chat:** make markdown hyperlinks clickable ([#619](https://github.com/cedricziel/assistant/issues/619)) ([#724](https://github.com/cedricziel/assistant/issues/724)) ([8a5ac8c](https://github.com/cedricziel/assistant/commit/8a5ac8c58ebd1a502dbae86836eedec85d237637))
* **web-ui:** centralised theme tokens + contrast audit + lint enforcement ([#266](https://github.com/cedricziel/assistant/issues/266)) ([#727](https://github.com/cedricziel/assistant/issues/727)) ([24e3b14](https://github.com/cedricziel/assistant/commit/24e3b14f03eb1668dcb132b0509aad8287160fd8))
* **web-ui:** collapsible iPad-landscape sidebar with persistence ([#620](https://github.com/cedricziel/assistant/issues/620)) ([#725](https://github.com/cedricziel/assistant/issues/725)) ([0754157](https://github.com/cedricziel/assistant/commit/0754157b986a0a60933ba517715eb263ac761700))
* **web-ui:** dedicated tool-call cards in trace detail ([#265](https://github.com/cedricziel/assistant/issues/265)) ([#726](https://github.com/cedricziel/assistant/issues/726)) ([243856f](https://github.com/cedricziel/assistant/commit/243856feaf994bad7617655fdfe9708f4218c860))

## [0.1.152](https://github.com/cedricziel/assistant/compare/v0.1.151...v0.1.152) (2026-05-16)


### Features

* **runtime:** auto-title conversations via turn.result consumer ([#722](https://github.com/cedricziel/assistant/issues/722)) ([a6528ef](https://github.com/cedricziel/assistant/commit/a6528efc9a0c63183b133691753d958b558144ab))


### Bug Fixes

* **app:** web favicon + PWA maskable icons match brand ([#721](https://github.com/cedricziel/assistant/issues/721)) ([b186134](https://github.com/cedricziel/assistant/commit/b18613440a10b83497be8972eb09977eeaef7729))
* **chat:** drop empty bubbles for tool-only assistant history rows ([#717](https://github.com/cedricziel/assistant/issues/717)) ([73c75d6](https://github.com/cedricziel/assistant/commit/73c75d68784a3e7ba86cc717897b69237b66c866))

## [0.1.151](https://github.com/cedricziel/assistant/compare/v0.1.150...v0.1.151) (2026-05-10)


### Bug Fixes

* **app:** login form Tab traversal + password manager autofill ([#695](https://github.com/cedricziel/assistant/issues/695)) ([589aa99](https://github.com/cedricziel/assistant/commit/589aa99661fc455984b4292a0d1209b439563a10))
* **packaging:** detect legacy units via wants/ symlinks during migration ([#700](https://github.com/cedricziel/assistant/issues/700)) ([719f29f](https://github.com/cedricziel/assistant/commit/719f29f077479fb4393b4f99cbf45d9de7878963))

## [0.1.150](https://github.com/cedricziel/assistant/compare/v0.1.149...v0.1.150) (2026-05-10)


### Features

* **packaging:** single orchestrator unit + ASSISTANT_INTERFACES env ([#697](https://github.com/cedricziel/assistant/issues/697)) ([164896c](https://github.com/cedricziel/assistant/commit/164896c0782749fe8a09b1347ac5df296d2db908))
* **web-ui:** --public-url for OAuth issuer + agent card ([#696](https://github.com/cedricziel/assistant/issues/696)) ([626ea24](https://github.com/cedricziel/assistant/commit/626ea24b1d6cfc4c46f864941c62ce48259898af))

## [0.1.149](https://github.com/cedricziel/assistant/compare/v0.1.148...v0.1.149) (2026-05-10)


### Bug Fixes

* **app:** logout button missing on macOS / iOS Cupertino paths ([#693](https://github.com/cedricziel/assistant/issues/693)) ([d2681db](https://github.com/cedricziel/assistant/commit/d2681db3171a07f64b3b49c3af6ea8a8fcae8fba))

## [0.1.148](https://github.com/cedricziel/assistant/compare/v0.1.147...v0.1.148) (2026-05-10)


### Features

* **app:** expose logout on native (rename performWebLogout → performLogout) ([#689](https://github.com/cedricziel/assistant/issues/689)) ([e1456d9](https://github.com/cedricziel/assistant/commit/e1456d930eb29d50094849aafa115758361aec23))
* **app:** use EventSource for SSE on web (conversation list) ([#692](https://github.com/cedricziel/assistant/issues/692)) ([3d74042](https://github.com/cedricziel/assistant/commit/3d740420e928bfc68ba307788c7ddbc1387551c6))


### Bug Fixes

* **app:** close affordance + hide change-org for single-org users ([#690](https://github.com/cedricziel/assistant/issues/690)) ([ed35cae](https://github.com/cedricziel/assistant/commit/ed35cae430b29ff67d47e4bf7baf6ac57431438d))

## [0.1.147](https://github.com/cedricziel/assistant/compare/v0.1.146...v0.1.147) (2026-05-09)


### Bug Fixes

* **app:** web session resilience — corruption detection, banner, persistence, SW versioning ([#687](https://github.com/cedricziel/assistant/issues/687)) ([dc25b9a](https://github.com/cedricziel/assistant/commit/dc25b9ac08aec0abcd50d3f43fcc8d03f6e5b8f4))

## [0.1.146](https://github.com/cedricziel/assistant/compare/v0.1.145...v0.1.146) (2026-05-09)


### Features

* **web-ui:** document 401 on multi-org endpoints + ErrorBody envelope ([#686](https://github.com/cedricziel/assistant/issues/686)) ([69fa27f](https://github.com/cedricziel/assistant/commit/69fa27fe8e35f3727e2a641845043fabce64f843))


### Bug Fixes

* **app:** handle 401s and space-selector race conditions ([#685](https://github.com/cedricziel/assistant/issues/685)) ([14a6d34](https://github.com/cedricziel/assistant/commit/14a6d34360f4c23ef34d4b65b59a380a5e7dfc59))
* **integration-tests:** bump LLM timeout and cap iterations for CPU CI ([#683](https://github.com/cedricziel/assistant/issues/683)) ([72d0e0f](https://github.com/cedricziel/assistant/commit/72d0e0ff53ab817cd71a6401f24617aa2cf54526))

## [0.1.145](https://github.com/cedricziel/assistant/compare/v0.1.144...v0.1.145) (2026-04-28)


### Bug Fixes

* **web-ui:** JWT carries real org_id from user record ([#676](https://github.com/cedricziel/assistant/issues/676)) ([a60c431](https://github.com/cedricziel/assistant/commit/a60c4312f467cad9e0d6d04eaeba58786fa194cd))

## [0.1.144](https://github.com/cedricziel/assistant/compare/v0.1.143...v0.1.144) (2026-04-28)


### Features

* **runtime:** bound LLM retry/redelivery to prevent credit drain ([#672](https://github.com/cedricziel/assistant/issues/672)) ([fc77ef5](https://github.com/cedricziel/assistant/commit/fc77ef5d88d698cb816953af166e290afac09ab8))

## [0.1.143](https://github.com/cedricziel/assistant/compare/v0.1.142...v0.1.143) (2026-04-26)


### Features

* **multi-org:** runtime cutover, migrate finalize, doctor drift ([#668](https://github.com/cedricziel/assistant/issues/668)) ([a5bba84](https://github.com/cedricziel/assistant/commit/a5bba84f1c2a35ace9598f3cddc8f1c219f1a8a9))

## [0.1.142](https://github.com/cedricziel/assistant/compare/v0.1.141...v0.1.142) (2026-04-26)


### Features

* **packaging:** ship assistant-matrix systemd user unit ([bb57a92](https://github.com/cedricziel/assistant/commit/bb57a9239cc9b0e14adada77ad826040a04b3c25))

## [0.1.141](https://github.com/cedricziel/assistant/compare/v0.1.140...v0.1.141) (2026-04-26)


### Features

* **app:** self-service Account screen for name/email/password ([#662](https://github.com/cedricziel/assistant/issues/662)) ([68160ef](https://github.com/cedricziel/assistant/commit/68160eff277a87f75aed4a773111644f8a44c9bd))
* **auth:** self-service-account proposal + bulk refresh-token revocation ([#658](https://github.com/cedricziel/assistant/issues/658)) ([7cb55fe](https://github.com/cedricziel/assistant/commit/7cb55fedb0557c3024bf2803308b890339ef3e9f))
* **cli:** `assistant account` subcommand ([#663](https://github.com/cedricziel/assistant/issues/663)) ([35e4df1](https://github.com/cedricziel/assistant/commit/35e4df1f291914ab86857508c35876dddee8cd55))
* **web-ui:** self-service /api/users/me account endpoints ([#660](https://github.com/cedricziel/assistant/issues/660)) ([f007aa2](https://github.com/cedricziel/assistant/commit/f007aa206164c98bad463448cedeb6e77489ed3d))

## [0.1.140](https://github.com/cedricziel/assistant/compare/v0.1.139...v0.1.140) (2026-04-25)


### Bug Fixes

* **oauth:** OpenAPI annotation fixes and client registration hardening ([#655](https://github.com/cedricziel/assistant/issues/655)) ([d2fafd5](https://github.com/cedricziel/assistant/commit/d2fafd595fbe3459d5e9143e42261cc50b086621))

## [0.1.139](https://github.com/cedricziel/assistant/compare/v0.1.138...v0.1.139) (2026-04-25)


### Features

* **app:** switch OAuthService to generated OauthApi client ([#654](https://github.com/cedricziel/assistant/issues/654)) ([45a8949](https://github.com/cedricziel/assistant/commit/45a89493725b7e500395c70fd1517afba13073ac))


### Bug Fixes

* **auth:** harden OAuth2 — mandatory PKCE, redirect validation, open redirect fix ([#653](https://github.com/cedricziel/assistant/issues/653)) ([777d143](https://github.com/cedricziel/assistant/commit/777d14311362e86ea6669bfb32ceb0975ab1d2ed))
* **web-ui:** use OrgPoolFactory for org.db resolution ([#651](https://github.com/cedricziel/assistant/issues/651)) ([613a429](https://github.com/cedricziel/assistant/commit/613a42952460533b6424abc87faf6fc6af4398f2))

## [0.1.138](https://github.com/cedricziel/assistant/compare/v0.1.137...v0.1.138) (2026-04-25)


### Bug Fixes

* **app:** handle Dio redirect exceptions in OAuth2 login ([#649](https://github.com/cedricziel/assistant/issues/649)) ([cc8bb9f](https://github.com/cedricziel/assistant/commit/cc8bb9fc76f2050667125ef1014472365b778188))

## [0.1.137](https://github.com/cedricziel/assistant/compare/v0.1.136...v0.1.137) (2026-04-25)


### Bug Fixes

* **storage:** create org.db at install root during migration ([#646](https://github.com/cedricziel/assistant/issues/646)) ([d2752d9](https://github.com/cedricziel/assistant/commit/d2752d9fd48b82adc68f26f3f1b617416a2e55cd))
* **storage:** OrgPoolFactory.org_db_path() returns root-level path ([#648](https://github.com/cedricziel/assistant/issues/648)) ([8852670](https://github.com/cedricziel/assistant/commit/8852670ae3172cfa49f09be4968158f68bab0941))

## [0.1.136](https://github.com/cedricziel/assistant/compare/v0.1.135...v0.1.136) (2026-04-25)


### Features

* **app:** Flutter multi-user UI — space switcher, API keys, admin screens ([#644](https://github.com/cedricziel/assistant/issues/644)) ([5fa17f6](https://github.com/cedricziel/assistant/commit/5fa17f60527f37d6bf40cd6b482b92f1d2018bd9))
* **app:** OAuth2 login flow with PKCE and dual-mode auth ([#642](https://github.com/cedricziel/assistant/issues/642)) ([0e667a7](https://github.com/cedricziel/assistant/commit/0e667a747632b3bc6513819a94442a5a95b37a8f))
* **app:** org/space selector after OAuth2 login ([#643](https://github.com/cedricziel/assistant/issues/643)) ([d25761c](https://github.com/cedricziel/assistant/commit/d25761cd14305ebb25cafabbdc104fb56e74159c))
* **app:** theme-aware Mermaid diagrams from ColorScheme ([#637](https://github.com/cedricziel/assistant/issues/637)) ([8184d6b](https://github.com/cedricziel/assistant/commit/8184d6babfff231f24ecb3bae445d6a0b2071cb5))
* **auth:** OAuth2 server — PKCE, auth code grant, device code, client registration ([#612](https://github.com/cedricziel/assistant/issues/612)) ([902f791](https://github.com/cedricziel/assistant/commit/902f7914f684084e48c4e172827be6a9351949c4))
* **auth:** OIDC federation, API keys, middleware, and AuthProvider implementations ([#615](https://github.com/cedricziel/assistant/issues/615)) ([581f260](https://github.com/cedricziel/assistant/commit/581f260ca3a6b9d577d5f544c431a8df8e1d7e6c))
* **cli:** add `assistant doctor` subcommand ([#632](https://github.com/cedricziel/assistant/issues/632)) ([adc3b5f](https://github.com/cedricziel/assistant/commit/adc3b5f3665c41eecaa2b04ec83f95805ffd7c17))
* **cli:** OAuth2 device code login, api-keys, and credential storage ([#639](https://github.com/cedricziel/assistant/issues/639)) ([9ab0f3c](https://github.com/cedricziel/assistant/commit/9ab0f3c31380ef02eec975e26e0ef97ceb9d93fa))
* core identity types, auth abstractions, and assistant-auth crate ([#610](https://github.com/cedricziel/assistant/issues/610)) ([0916a4d](https://github.com/cedricziel/assistant/commit/0916a4de99974979660ea5cf65c15d0de03348af))
* **llm-provider:** add OpenRouter provider with shared Chat Completions base ([#633](https://github.com/cedricziel/assistant/issues/633)) ([a59bb43](https://github.com/cedricziel/assistant/commit/a59bb43bf112e216057dc0393a5f6b27dd410c3c))
* **openspec:** rich output rendering — SVG + interface-aware capabilities ([#613](https://github.com/cedricziel/assistant/issues/613)) ([617f86a](https://github.com/cedricziel/assistant/commit/617f86ad90ebabcd1b6321b47c9d18617daa6e90))
* **runtime:** runtime identity threading — ChannelRunner, scheduler, adapter registry ([#636](https://github.com/cedricziel/assistant/issues/636)) ([621ff11](https://github.com/cedricziel/assistant/commit/621ff1150c3605afa7b96a05d3fd66172aaa72cb))
* **runtime:** storage migration + runtime AuthContext threading ([#634](https://github.com/cedricziel/assistant/issues/634)) ([a2f95c5](https://github.com/cedricziel/assistant/commit/a2f95c568f1a8f066f32928b41527c652bf67a98))
* **storage:** conversation/persona user-scoping and message sender identity ([#617](https://github.com/cedricziel/assistant/issues/617)) ([a42374f](https://github.com/cedricziel/assistant/commit/a42374fc45902c5da88a49d407d5c8fff560931d))
* **storage:** org/space database layer with multi-tenant stores ([#616](https://github.com/cedricziel/assistant/issues/616)) ([c1bbb89](https://github.com/cedricziel/assistant/commit/c1bbb89f04ad1a594a8ae4ca1b687f08d32c1e59))
* **web-ui:** auth middleware rewrite — JWT, API key, permission guards, session cookies ([#621](https://github.com/cedricziel/assistant/issues/621)) ([bcf19bd](https://github.com/cedricziel/assistant/commit/bcf19bd0666d5534c9050aa1d122a7756b9847cf))
* **web-ui:** auto-migrate legacy layout on startup ([#645](https://github.com/cedricziel/assistant/issues/645)) ([e7249f1](https://github.com/cedricziel/assistant/commit/e7249f1cfe1adfcebe1393b641bcf6592e7f30c0))
* **web-ui:** catalog, interfaces, bindings, templates API with AuthContext ([#630](https://github.com/cedricziel/assistant/issues/630)) ([3c8cfe8](https://github.com/cedricziel/assistant/commit/3c8cfe83553e84711eb6d8ca115884f914703b62))
* **web-ui:** management API endpoints for orgs, users, spaces, members, API keys ([#629](https://github.com/cedricziel/assistant/issues/629)) ([d18e68d](https://github.com/cedricziel/assistant/commit/d18e68d40286a40633ae54f1df891eb33dd71051))
* **web-ui:** OAuth2 endpoints — authorize, token, device flow, registration, revocation ([#618](https://github.com/cedricziel/assistant/issues/618)) ([3e7d565](https://github.com/cedricziel/assistant/commit/3e7d5657d687d3886b1514be3c36ccb4b9887490))
* **web-ui:** OIDC IdP callback — complete external IdP login flow ([#626](https://github.com/cedricziel/assistant/issues/626)) ([3ea6165](https://github.com/cedricziel/assistant/commit/3ea616569bf982791a0e396bc00c5dccb6aabf58))


### Bug Fixes

* **runtime:** prevent context window overflow with provider-aware compaction ([#635](https://github.com/cedricziel/assistant/issues/635)) ([782c6dd](https://github.com/cedricziel/assistant/commit/782c6dd76677c9efd837b5dc7f39701e4c17a591))
* **web-ui:** restore /setup auto-connect and update screenshot baselines ([#631](https://github.com/cedricziel/assistant/issues/631)) ([0afac30](https://github.com/cedricziel/assistant/commit/0afac3075853e7a46703656d95aca64a0a079a8b))

## [0.1.135](https://github.com/cedricziel/assistant/compare/v0.1.134...v0.1.135) (2026-04-22)


### Features

* **web-ui:** route traces, logs, and analytics through pluggable backends ([#605](https://github.com/cedricziel/assistant/issues/605)) ([1583bc1](https://github.com/cedricziel/assistant/commit/1583bc171b1e5bd639faf2236b1486584ff05c18))


### Bug Fixes

* **app:** share extension credential sync — direct Keychain writes via IOSOptions ([#606](https://github.com/cedricziel/assistant/issues/606)) ([d48ffff](https://github.com/cedricziel/assistant/commit/d48ffffd55dc58ead7d6e1fbf0843ab6a27673ff))

## [0.1.134](https://github.com/cedricziel/assistant/compare/v0.1.133...v0.1.134) (2026-04-22)


### Features

* **app:** SSE client robustness — backoff, auto-reconnect, heartbeat timeout ([#604](https://github.com/cedricziel/assistant/issues/604)) ([c9fb3d5](https://github.com/cedricziel/assistant/commit/c9fb3d51a75641c31ccd5693bd797d29299e006c))
* consolidate five interface crates into assistant-interfaces ([#601](https://github.com/cedricziel/assistant/issues/601)) ([3225eb3](https://github.com/cedricziel/assistant/commit/3225eb3a9bf3be1de658f1cac04193eebaae245c))

## [0.1.133](https://github.com/cedricziel/assistant/compare/v0.1.132...v0.1.133) (2026-04-22)


### Features

* consolidate LLM providers and move types to core ([#599](https://github.com/cedricziel/assistant/issues/599)) ([1b3c23b](https://github.com/cedricziel/assistant/commit/1b3c23bf3f857ef02bcc9053961be64d3d081258))
* **runtime:** crash recovery for orphaned SSE runs and server-side sequence tracking ([#600](https://github.com/cedricziel/assistant/issues/600)) ([3814720](https://github.com/cedricziel/assistant/commit/38147208aa0132f0186e577c5deb1759aa958977))
* **runtime:** propagate tool_call_id for stable tool-call correlation ([#597](https://github.com/cedricziel/assistant/issues/597)) ([bc70c33](https://github.com/cedricziel/assistant/commit/bc70c3389fdf2cba4897d9c6f275ea9c231d7bf8))


### Bug Fixes

* **app:** render tool calls as timeline entries and fix streaming progress indicator ([#595](https://github.com/cedricziel/assistant/issues/595)) ([aa706ee](https://github.com/cedricziel/assistant/commit/aa706ee72e8fda71572d7d8589740d624e0cedb6))
* **web-ui:** align SSE with spec and harden for production ([#598](https://github.com/cedricziel/assistant/issues/598)) ([19c9898](https://github.com/cedricziel/assistant/commit/19c98987739d070abadc3ec0b97151e3ca3912df))

## [0.1.132](https://github.com/cedricziel/assistant/compare/v0.1.131...v0.1.132) (2026-04-21)


### Features

* **workflows:** workflow editor UX improvements and node disable ([#592](https://github.com/cedricziel/assistant/issues/592)) ([2de6289](https://github.com/cedricziel/assistant/commit/2de62893c989354dfaf38729be63f6d7638a97a0))


### Bug Fixes

* **app:** retain chat input focus after sending and improve cursor visibility ([#593](https://github.com/cedricziel/assistant/issues/593)) ([06b6572](https://github.com/cedricziel/assistant/commit/06b657213ef6b301d42ef004620e5c2a5f024b2d))
* **ci:** disable code signing for ShareExtension in macOS CI build ([#588](https://github.com/cedricziel/assistant/issues/588)) ([47be819](https://github.com/cedricziel/assistant/commit/47be819c72e2bc9a9078b2141f912df8e0b7dc17))
* **integration-tests:** speed up smoke tests on CPU-only CI runners ([#589](https://github.com/cedricziel/assistant/issues/589)) ([e037b71](https://github.com/cedricziel/assistant/commit/e037b71092fccbc9554e21f02d075078847f28fa))

## [0.1.131](https://github.com/cedricziel/assistant/compare/v0.1.130...v0.1.131) (2026-04-21)


### Features

* **app:** add Cmd+N / Ctrl+N shortcut to create new chat ([#587](https://github.com/cedricziel/assistant/issues/587)) ([90877f2](https://github.com/cedricziel/assistant/commit/90877f2ee6335d3404e3ff4dfed9f4f704823f8e))
* **app:** add collapsible sidebar on wide screens ([#585](https://github.com/cedricziel/assistant/issues/585)) ([53ccd78](https://github.com/cedricziel/assistant/commit/53ccd7860398a9eae49cd48739b815232abbcc6d))
* **runtime:** enable skill learning for subagent turns ([#582](https://github.com/cedricziel/assistant/issues/582)) ([53a2471](https://github.com/cedricziel/assistant/commit/53a2471f148eea9a6feb02c738fb61e8a65633aa))


### Bug Fixes

* **flutter:** surface clear error on 401 in conversation stream ([#584](https://github.com/cedricziel/assistant/issues/584)) ([446f002](https://github.com/cedricziel/assistant/commit/446f0022cc334c6c7a28d37be386e056249a7ae2))
* **runtime:** prevent orphaned tool results from breaking Moonshot API ([#586](https://github.com/cedricziel/assistant/issues/586)) ([3b5661a](https://github.com/cedricziel/assistant/commit/3b5661a6eeb179f55bf1bd05e5768ae13aabea0b))

## [0.1.130](https://github.com/cedricziel/assistant/compare/v0.1.129...v0.1.130) (2026-04-21)


### Bug Fixes

* **ci:** move macOS signing and notarization into fastlane ([#580](https://github.com/cedricziel/assistant/issues/580)) ([26187eb](https://github.com/cedricziel/assistant/commit/26187ebd5d63edd9c1dc51f810db8dc6ec09bf40))

## [0.1.129](https://github.com/cedricziel/assistant/compare/v0.1.128...v0.1.129) (2026-04-21)


### Bug Fixes

* **ci:** add fastlane match provisioning for macOS desktop build ([#578](https://github.com/cedricziel/assistant/issues/578)) ([f85372b](https://github.com/cedricziel/assistant/commit/f85372b59a6d0232aacf5d60436cecd1556d25eb))

## [0.1.128](https://github.com/cedricziel/assistant/compare/v0.1.127...v0.1.128) (2026-04-20)


### Features

* **app:** adaptive streaming timeline widgets ([#568](https://github.com/cedricziel/assistant/issues/568)) ([fc01bf8](https://github.com/cedricziel/assistant/commit/fc01bf8003032af7db59eb92199e415547a1c0c6))
* **app:** add connectivity_plus for network awareness ([#562](https://github.com/cedricziel/assistant/issues/562)) ([be5c72a](https://github.com/cedricziel/assistant/commit/be5c72add9aeb3b0d7982836e329a05d7cd6e517))
* **app:** add outward sharing and save-as for messages, images, and audio ([#565](https://github.com/cedricziel/assistant/issues/565)) ([575c607](https://github.com/cedricziel/assistant/commit/575c607eaa02e951bdc1df46e167c9524efeb8cb))
* **runtime:** autonomous skill learning and self-improvement ([#571](https://github.com/cedricziel/assistant/issues/571)) ([a275be0](https://github.com/cedricziel/assistant/commit/a275be05c6009232d170478cf3eac9a78ec0246a))
* **runtime:** stream thinking, tool calls, and subagent events to clients ([#567](https://github.com/cedricziel/assistant/issues/567)) ([e01091e](https://github.com/cedricziel/assistant/commit/e01091eddf2a2ec36380c0072d56497bc4e2ba69))
* **web-ui,app:** throttle thinking persistence and handle cancelled subagents ([#570](https://github.com/cedricziel/assistant/issues/570)) ([0c9e0f2](https://github.com/cedricziel/assistant/commit/0c9e0f273d433ebf5b05de2547f08a27f8faf735))


### Bug Fixes

* **app:** update macOS code signing and add missing connectivity_plus pod ([#569](https://github.com/cedricziel/assistant/issues/569)) ([82f82e5](https://github.com/cedricziel/assistant/commit/82f82e51578143605fae03cdd2e448e9e253c2c8))
* **release:** add ShareExtension provisioning profile to match ([#564](https://github.com/cedricziel/assistant/issues/564)) ([0580c64](https://github.com/cedricziel/assistant/commit/0580c64432dd4c6c51da9c3ad333db3d11d66b20))
* **release:** bump macOS deployment target to 26.0 ([#566](https://github.com/cedricziel/assistant/issues/566)) ([c585fa5](https://github.com/cedricziel/assistant/commit/c585fa57879cc3fdcf0cf1a3c0ff3e3e55a1501c))

## [0.1.127](https://github.com/cedricziel/assistant/compare/v0.1.126...v0.1.127) (2026-04-20)


### Bug Fixes

* **release:** sign PlugIns/*.appex for macOS notarization ([#560](https://github.com/cedricziel/assistant/issues/560)) ([7a325f2](https://github.com/cedricziel/assistant/commit/7a325f272b916e0c2a0c61d028f912a3e867171c))

## [0.1.126](https://github.com/cedricziel/assistant/compare/v0.1.125...v0.1.126) (2026-04-20)


### Features

* expand attachment support and add native share extensions ([#552](https://github.com/cedricziel/assistant/issues/552)) ([abb6586](https://github.com/cedricziel/assistant/commit/abb6586200dfe6f673e65af18a04f1fe1d923271))
* reactive conversation list via SSE streaming ([#546](https://github.com/cedricziel/assistant/issues/546)) ([d1a1c6f](https://github.com/cedricziel/assistant/commit/d1a1c6f7240baab01c9dd080503a39c5a78f02b9))

## [0.1.125](https://github.com/cedricziel/assistant/compare/v0.1.124...v0.1.125) (2026-04-20)


### Bug Fixes

* **app:** remove dart:io Platform crash on web, add error screen ([#555](https://github.com/cedricziel/assistant/issues/555)) ([43a8358](https://github.com/cedricziel/assistant/commit/43a83585ba334f061ed39a9325abbb265e0457a1))
* **release:** include openapi.json in release-please version bumps ([#557](https://github.com/cedricziel/assistant/issues/557)) ([e47a3bf](https://github.com/cedricziel/assistant/commit/e47a3bf374ccd5fff98a4b05bb64ee6ea5c4b480))

## [0.1.124](https://github.com/cedricziel/assistant/compare/v0.1.123...v0.1.124) (2026-04-19)


### Features

* **app:** silent SSE stream reconnection on iOS background/resume ([#547](https://github.com/cedricziel/assistant/issues/547)) ([b7aa3c7](https://github.com/cedricziel/assistant/commit/b7aa3c7401603f28e71a5edf89892a88028f7437))
* **app:** slash-command autocomplete and timeline integration ([#550](https://github.com/cedricziel/assistant/issues/550)) ([132e5d7](https://github.com/cedricziel/assistant/commit/132e5d77f6e4ede1db29ce80d6d160e0fd634521))
* **shortcuts:** Apple Shortcuts integration via shared Swift Package ([#545](https://github.com/cedricziel/assistant/issues/545)) ([72512db](https://github.com/cedricziel/assistant/commit/72512db067b3a69c4bb6e7c61fe13069ec129fb2))
* **slack:** restore mention/thread-based message filtering ([#549](https://github.com/cedricziel/assistant/issues/549)) ([7413439](https://github.com/cedricziel/assistant/commit/7413439c086403620ef59bcac1ef31ecc8ba64e9))
* unified slash-command system across all interfaces ([#540](https://github.com/cedricziel/assistant/issues/540)) ([8be6acd](https://github.com/cedricziel/assistant/commit/8be6acd9d48c5820e341367548b76bb0ca43d6e5))

## [0.1.123](https://github.com/cedricziel/assistant/compare/v0.1.122...v0.1.123) (2026-04-19)


### Features

* **app:** adaptive widget polish — Phase 4 Apple-native UX ([#541](https://github.com/cedricziel/assistant/issues/541)) ([064e981](https://github.com/cedricziel/assistant/commit/064e981bf07782a000763965510bd35654a6b060))

## [0.1.122](https://github.com/cedricziel/assistant/compare/v0.1.121...v0.1.122) (2026-04-19)


### Features

* **app:** Cupertino page chrome — large titles and adaptive nav bars ([#538](https://github.com/cedricziel/assistant/issues/538)) ([7dbc868](https://github.com/cedricziel/assistant/commit/7dbc8680381a42dcf7eac424688b7035c7365f4f))
* **app:** CupertinoTabBar and sidebar navigation for iOS/iPadOS ([#535](https://github.com/cedricziel/assistant/issues/535)) ([83e1c28](https://github.com/cedricziel/assistant/commit/83e1c2833cb243ae72ef27d0d4b8797f612c728f))


### Bug Fixes

* **app:** convert HEIC images to PNG before upload on iOS ([#539](https://github.com/cedricziel/assistant/issues/539)) ([1d4f971](https://github.com/cedricziel/assistant/commit/1d4f97190cc2abd06dd4e579f4e59c2cd7807752))
* **app:** pass MIME type to audioplayers BytesSource on iOS ([#537](https://github.com/cedricziel/assistant/issues/537)) ([8f3c458](https://github.com/cedricziel/assistant/commit/8f3c458bde1fc678ec61d00074fee4088a240bda))

## [0.1.121](https://github.com/cedricziel/assistant/compare/v0.1.120...v0.1.121) (2026-04-19)


### Features

* **app:** add Siri and Action Button integration ([#532](https://github.com/cedricziel/assistant/issues/532)) ([a057403](https://github.com/cedricziel/assistant/commit/a057403b9b3fa6138a54bd7de7fe6c0a23e38e94))
* **app:** Apple-native UX foundation — Phase 1 ([#531](https://github.com/cedricziel/assistant/issues/531)) ([3438693](https://github.com/cedricziel/assistant/commit/34386930966dce8d386d3ead5e83ee3ddbed152a))


### Bug Fixes

* **app:** add MaterialLocalizations to CupertinoApp shell ([#534](https://github.com/cedricziel/assistant/issues/534)) ([15d01eb](https://github.com/cedricziel/assistant/commit/15d01ebf7b284a7b1489603b4dc05e853af6ee29))

## [0.1.120](https://github.com/cedricziel/assistant/compare/v0.1.119...v0.1.120) (2026-04-18)


### Bug Fixes

* **ci:** configure manual code signing for iOS archive in CI ([#528](https://github.com/cedricziel/assistant/issues/528)) ([c1cfe76](https://github.com/cedricziel/assistant/commit/c1cfe766774955c56374a15596462521d8181042))
* **web-ui:** vendor swagger-ui assets to avoid CI download failures ([#527](https://github.com/cedricziel/assistant/issues/527)) ([205c125](https://github.com/cedricziel/assistant/commit/205c125b0ec04194009e85678ff0d34bc8cb590d))

## [0.1.119](https://github.com/cedricziel/assistant/compare/v0.1.118...v0.1.119) (2026-04-18)


### Features

* chat timeline sections for thinking, tool calls, and subagents ([#523](https://github.com/cedricziel/assistant/issues/523)) ([c0eb280](https://github.com/cedricziel/assistant/commit/c0eb280d4c0d5e06a2e1d1950ee9275140554f10))


### Bug Fixes

* **ci:** use macos-26 runner for iOS builds ([#526](https://github.com/cedricziel/assistant/issues/526)) ([d36ec04](https://github.com/cedricziel/assistant/commit/d36ec04abc41e54f56f2da5d118b7b233cff42ed))
* **updater:** disable self-update feature on iOS to prevent crash ([#501](https://github.com/cedricziel/assistant/issues/501)) ([a557757](https://github.com/cedricziel/assistant/commit/a557757fdbe820eb55e2e8b0e3851a63160f2e10)), closes [#420](https://github.com/cedricziel/assistant/issues/420)

## [0.1.118](https://github.com/cedricziel/assistant/compare/v0.1.117...v0.1.118) (2026-04-18)


### Bug Fixes

* **ci:** add cocoapods to Gemfile for iOS TestFlight builds ([#521](https://github.com/cedricziel/assistant/issues/521)) ([3c0132e](https://github.com/cedricziel/assistant/commit/3c0132e9d5425c08303b7dd2c1f1625f9c03775c))

## [0.1.117](https://github.com/cedricziel/assistant/compare/v0.1.116...v0.1.117) (2026-04-18)


### Bug Fixes

* **ci:** reinstall CocoaPods with correct Ruby version in iOS TestFlight job ([#518](https://github.com/cedricziel/assistant/issues/518)) ([3f7cfb3](https://github.com/cedricziel/assistant/commit/3f7cfb3914487e4084ce563214d6d20df8ce97cc))

## [0.1.116](https://github.com/cedricziel/assistant/compare/v0.1.115...v0.1.116) (2026-04-18)


### Bug Fixes

* gate PwaUpdateListener to web-only ([#502](https://github.com/cedricziel/assistant/issues/502)) ([e6287fc](https://github.com/cedricziel/assistant/commit/e6287fc268819e6ef03b62944e104cd2607ecf38)), closes [#419](https://github.com/cedricziel/assistant/issues/419)

## [0.1.115](https://github.com/cedricziel/assistant/compare/v0.1.114...v0.1.115) (2026-04-18)


### Features

* **chat:** render user voice messages as mini audio player ([#514](https://github.com/cedricziel/assistant/issues/514)) ([7f506cd](https://github.com/cedricziel/assistant/commit/7f506cdaaf21c36388c6c3522e4a104f8303356d))
* **fastlane:** iOS release automation setup ([#418](https://github.com/cedricziel/assistant/issues/418)) ([43085a8](https://github.com/cedricziel/assistant/commit/43085a80db62c2c737e40750feb2c28476e7329b))
* **tts:** auto-detect language for Deepgram TTS voice selection ([#515](https://github.com/cedricziel/assistant/issues/515)) ([3c54e07](https://github.com/cedricziel/assistant/commit/3c54e07b9dc35291c07e2e34c6390d7917fc1e80))


### Bug Fixes

* **chat:** fix inline image 401 by watching auth profile reactively ([#512](https://github.com/cedricziel/assistant/issues/512)) ([4196b80](https://github.com/cedricziel/assistant/commit/4196b80b7a95efdae62f096a180832a85ab9e1dd))
* **transcription:** use valid Deepgram TTS model name aura-2-thalia-en ([#507](https://github.com/cedricziel/assistant/issues/507)) ([c7f8f78](https://github.com/cedricziel/assistant/commit/c7f8f7840c92d2b3bd962059d021f596154873bf))
* **workflow:** await task handle after abort to fix flaky test ([#516](https://github.com/cedricziel/assistant/issues/516)) ([46236de](https://github.com/cedricziel/assistant/commit/46236deb1f27688f061be2427bdc11970300aef2))

## [0.1.114](https://github.com/cedricziel/assistant/compare/v0.1.113...v0.1.114) (2026-04-18)


### Bug Fixes

* **app:** animate streaming dots indicator ([#508](https://github.com/cedricziel/assistant/issues/508)) ([7e80f49](https://github.com/cedricziel/assistant/commit/7e80f49492a1ce3676d33a2a3be9a3ccbf4fa9af))
* **app:** show image thumbnails immediately when sending ([#509](https://github.com/cedricziel/assistant/issues/509)) ([d253f46](https://github.com/cedricziel/assistant/commit/d253f468332dbfeb856aea251c1b5779ec55cbbe))
* **router:** preserve deep-link destination during async auth loading ([#511](https://github.com/cedricziel/assistant/issues/511)) ([65e3258](https://github.com/cedricziel/assistant/commit/65e325848ebc2358834068a36306fef616bf3bb4))

## [0.1.113](https://github.com/cedricziel/assistant/compare/v0.1.112...v0.1.113) (2026-04-17)


### Features

* **matrix:** add voice message support ([#488](https://github.com/cedricziel/assistant/issues/488)) ([0b58f2e](https://github.com/cedricziel/assistant/commit/0b58f2e64492d20d60b6c92eefe07a628bdcd516))


### Bug Fixes

* **analytics:** replace hardcoded colors with theme-aware equivalents ([#503](https://github.com/cedricziel/assistant/issues/503)) ([558e944](https://github.com/cedricziel/assistant/commit/558e944e86996e593895ff3924cf1f390332c1f0))
* **cli:** wire AudioStore into orchestrator for outbound audio delivery ([#505](https://github.com/cedricziel/assistant/issues/505)) ([47884a9](https://github.com/cedricziel/assistant/commit/47884a9999c359bc289fb53a020ff5a8852c0de4))
* **connection:** add isIOSPlatform helper and document iOS platform guards ([#504](https://github.com/cedricziel/assistant/issues/504)) ([652affe](https://github.com/cedricziel/assistant/commit/652affe58c9294938aa6f5d4c4532321e8d26686))
* **matrix:** collapse nested if-let to satisfy clippy ([#506](https://github.com/cedricziel/assistant/issues/506)) ([a1ad2dd](https://github.com/cedricziel/assistant/commit/a1ad2dd8b8fcd1db763f222860bf22836b575476))
* **notifications:** add iOS notification permission request and badge support ([#500](https://github.com/cedricziel/assistant/issues/500)) ([20393f7](https://github.com/cedricziel/assistant/commit/20393f75242ecf7b4b3259dca1815379ad76452b)), closes [#421](https://github.com/cedricziel/assistant/issues/421)

## [0.1.112](https://github.com/cedricziel/assistant/compare/v0.1.111...v0.1.112) (2026-04-17)


### Features

* **audio:** end-to-end audio pipeline across all messaging platforms ([#498](https://github.com/cedricziel/assistant/issues/498)) ([7a122a3](https://github.com/cedricziel/assistant/commit/7a122a3373bd06607b7d16e2ef60b601d963d53b))
* migrate workspace to Rust edition 2024 ([#495](https://github.com/cedricziel/assistant/issues/495)) ([7b6c674](https://github.com/cedricziel/assistant/commit/7b6c674a0def1700e95ebdd5954c7d3e4b51f1d4))


### Bug Fixes

* **runtime:** thread attachment_ids through run_turn* methods ([#497](https://github.com/cedricziel/assistant/issues/497)) ([56710b5](https://github.com/cedricziel/assistant/commit/56710b5ded4069c0ca0e95657df6cee7028c266a))

## [0.1.111](https://github.com/cedricziel/assistant/compare/v0.1.110...v0.1.111) (2026-04-17)


### Bug Fixes

* **app:** remove unresolved keychain-access-groups blocking macOS launch ([#491](https://github.com/cedricziel/assistant/issues/491)) ([c6845dc](https://github.com/cedricziel/assistant/commit/c6845dc77f514f6b475b6505577abef31f20b476))
* **hooks:** make pre-commit hook work in git worktrees ([#493](https://github.com/cedricziel/assistant/issues/493)) ([f17cf2f](https://github.com/cedricziel/assistant/commit/f17cf2f3f508fd0145ec34a18f08324d3731c1e3))


### Performance Improvements

* **ci:** speed up release pipeline with thin LTO and dedup macOS build ([#490](https://github.com/cedricziel/assistant/issues/490)) ([25202ae](https://github.com/cedricziel/assistant/commit/25202ae952b8f2a00bd1343606befae983441bda))

## [0.1.110](https://github.com/cedricziel/assistant/compare/v0.1.109...v0.1.110) (2026-04-16)


### Features

* **chat:** add meta action row and fix Deepgram TTS auth ([#487](https://github.com/cedricziel/assistant/issues/487)) ([98b2242](https://github.com/cedricziel/assistant/commit/98b2242f31873f116fc4465e6c306f3c4290b4d9))


### Bug Fixes

* **hooks:** warm Flutter deps before dart_pre_commit ([#486](https://github.com/cedricziel/assistant/issues/486)) ([a3a7a06](https://github.com/cedricziel/assistant/commit/a3a7a065a75618f1f91ee2ddfb62ca6b5fd55124))
* **images:** three bugs breaking image attachment flow ([#484](https://github.com/cedricziel/assistant/issues/484)) ([f7ae264](https://github.com/cedricziel/assistant/commit/f7ae26411627081730b59e8daaa57a2a9fdccabc))

## [0.1.109](https://github.com/cedricziel/assistant/compare/v0.1.108...v0.1.109) (2026-04-16)


### Bug Fixes

* **hooks:** use flutter pub run for dart_pre_commit ([#483](https://github.com/cedricziel/assistant/issues/483)) ([14730ff](https://github.com/cedricziel/assistant/commit/14730ffd4ab907c2eb40a6db676b942519a565be))
* **macos:** add file picker entitlement for sandboxed app ([#481](https://github.com/cedricziel/assistant/issues/481)) ([99b8cc8](https://github.com/cedricziel/assistant/commit/99b8cc8c5f6ee1e6ffc0041e4e247887cc001493))

## [0.1.108](https://github.com/cedricziel/assistant/compare/v0.1.107...v0.1.108) (2026-04-16)


### Features

* bidirectional image attachment support ([#479](https://github.com/cedricziel/assistant/issues/479)) ([cb492e7](https://github.com/cedricziel/assistant/commit/cb492e76aa6e1afc3243df23452cd439c7f2c1d0))

## [0.1.107](https://github.com/cedricziel/assistant/compare/v0.1.106...v0.1.107) (2026-04-16)


### Features

* **chat:** render mermaid diagrams and streaming markdown natively ([#477](https://github.com/cedricziel/assistant/issues/477)) ([15ed92e](https://github.com/cedricziel/assistant/commit/15ed92e1ecad3f25d4471b952a961392843429ed))
* **hooks:** add Flutter quality checks to pre-commit hook ([#476](https://github.com/cedricziel/assistant/issues/476)) ([09d5fc1](https://github.com/cedricziel/assistant/commit/09d5fc1818c71263eee20703039b3309226cbfdd))


### Bug Fixes

* **ci:** use ditto instead of zip to preserve macOS framework symlinks ([#475](https://github.com/cedricziel/assistant/issues/475)) ([a38a035](https://github.com/cedricziel/assistant/commit/a38a035b01888e156f4591b029d158dd46a9a714))

## [0.1.106](https://github.com/cedricziel/assistant/compare/v0.1.105...v0.1.106) (2026-04-16)


### Bug Fixes

* **chat:** gate audio button on per-message ttsAvailable flag ([#473](https://github.com/cedricziel/assistant/issues/473)) ([664a5f5](https://github.com/cedricziel/assistant/commit/664a5f5a8031e58dc1c289c719010b1a1fd8865d))

## [0.1.105](https://github.com/cedricziel/assistant/compare/v0.1.104...v0.1.105) (2026-04-16)


### Features

* **chat:** include tool call arguments and results in UI and API ([#471](https://github.com/cedricziel/assistant/issues/471)) ([b3a2b53](https://github.com/cedricziel/assistant/commit/b3a2b53ca0eab7c4f070c5c57fb7acad14824b50))

## [0.1.104](https://github.com/cedricziel/assistant/compare/v0.1.103...v0.1.104) (2026-04-16)


### Features

* durable conversation event log with SSE replay ([#469](https://github.com/cedricziel/assistant/issues/469)) ([afad95e](https://github.com/cedricziel/assistant/commit/afad95eff6bfc379e0fd1c209f30078f0c7b4cea))

## [0.1.103](https://github.com/cedricziel/assistant/compare/v0.1.102...v0.1.103) (2026-04-16)


### Features

* **chat:** add tts_available field to MessageSummary for accurate audio button visibility ([#467](https://github.com/cedricziel/assistant/issues/467)) ([af6ac56](https://github.com/cedricziel/assistant/commit/af6ac5677f7ca9f00416e6322da0bfb31c1284db))


### Bug Fixes

* **app:** repair web voice audio bugs — transcript bubble and play button 400 ([#464](https://github.com/cedricziel/assistant/issues/464)) ([7c64076](https://github.com/cedricziel/assistant/commit/7c6407623103652e989f4af5c230eeec770ba54e))

## [0.1.102](https://github.com/cedricziel/assistant/compare/v0.1.101...v0.1.102) (2026-04-16)


### Features

* **app:** render tool call chips inline in assistant message bubbles ([#465](https://github.com/cedricziel/assistant/issues/465)) ([98280b5](https://github.com/cedricziel/assistant/commit/98280b57f73679efa4ae861c9a226192de83ce9e))


### Bug Fixes

* **app:** fix provider race condition on page open + widget tests ([#463](https://github.com/cedricziel/assistant/issues/463)) ([06fb0ef](https://github.com/cedricziel/assistant/commit/06fb0ef41a06c2415a4c6bd447c63fc01a853e54))

## [0.1.101](https://github.com/cedricziel/assistant/compare/v0.1.100...v0.1.101) (2026-04-15)


### Bug Fixes

* **app:** use generated CapabilitiesApi — voice buttons now visible on web/PWA ([#461](https://github.com/cedricziel/assistant/issues/461)) ([b10647e](https://github.com/cedricziel/assistant/commit/b10647ee0a63fd7fdfff9513cdefb500130ca8f2))

## [0.1.100](https://github.com/cedricziel/assistant/compare/v0.1.99...v0.1.100) (2026-04-15)


### Features

* **interfaces:** propose working-signals change (hourglass queue + typing indicators + Slack setStatus) ([#456](https://github.com/cedricziel/assistant/issues/456)) ([34e25ab](https://github.com/cedricziel/assistant/commit/34e25ab66525d2bdc5470de4c04021815030d9c9))

## [0.1.99](https://github.com/cedricziel/assistant/compare/v0.1.98...v0.1.99) (2026-04-15)


### Features

* **web-ui:** replace default Flutter PWA icons with app icon ([#452](https://github.com/cedricziel/assistant/issues/452)) ([a5a2b83](https://github.com/cedricziel/assistant/commit/a5a2b8326bc0b2fe3d4fa6cc23d29598ccfff6cd)), closes [#443](https://github.com/cedricziel/assistant/issues/443)
* **web-ui:** voice messages — mic send (STT) + audio playback (TTS) ([#451](https://github.com/cedricziel/assistant/issues/451)) ([5b1c3e1](https://github.com/cedricziel/assistant/commit/5b1c3e1770af147d1ac1886c8866796bb813bbce))


### Bug Fixes

* **runtime:** increase default soft_threshold to 30k to prevent near-limit compaction miss ([#458](https://github.com/cedricziel/assistant/issues/458)) ([a2d415a](https://github.com/cedricziel/assistant/commit/a2d415a1911f576e2737306c6b6355e32ed12d3e))

## [0.1.98](https://github.com/cedricziel/assistant/compare/v0.1.97...v0.1.98) (2026-04-15)


### Features

* **app:** auto-scroll to latest message and add scroll-to-bottom FAB ([#450](https://github.com/cedricziel/assistant/issues/450)) ([2b94e7c](https://github.com/cedricziel/assistant/commit/2b94e7c138944e71a1bbc07a41d8c149d5e05fda))
* **skills:** add openapi-sync skill to enforce API spec discipline ([3b05268](https://github.com/cedricziel/assistant/commit/3b052687d35e3d99c0a3d1c32c687940f4e2da2c))


### Bug Fixes

* **app:** scroll chat to bottom when keyboard opens on iOS Safari ([#448](https://github.com/cedricziel/assistant/issues/448)) ([9644890](https://github.com/cedricziel/assistant/commit/96448906bd59ff97cf0ce86d5e615d0d7bc77c95))

## [0.1.97](https://github.com/cedricziel/assistant/compare/v0.1.96...v0.1.97) (2026-04-14)


### Features

* **web-ui:** voice message send and receive ([#434](https://github.com/cedricziel/assistant/issues/434)) ([8e8ae35](https://github.com/cedricziel/assistant/commit/8e8ae35166033c6e2d6a1d87b1941329c9f2479a))

## [0.1.96](https://github.com/cedricziel/assistant/compare/v0.1.95...v0.1.96) (2026-04-14)


### Features

* **runtime:** route scheduler output to persona home channel ([#438](https://github.com/cedricziel/assistant/issues/438)) ([aaf92ec](https://github.com/cedricziel/assistant/commit/aaf92ec0fe9fb429d496fc617007e1ccb08bb728))


### Bug Fixes

* **app:** persist web session across hard reloads ([#440](https://github.com/cedricziel/assistant/issues/440)) ([4c9e28b](https://github.com/cedricziel/assistant/commit/4c9e28b6c6cb523fbdd827f8e3cf511c3830496b))
* **interface-cli:** wire transcription provider to Matrix interface ([291111b](https://github.com/cedricziel/assistant/commit/291111bfc72a24c01430d2f4c0941120db85fe8c))
* **pwa:** Safari install prompt and update detection ([#439](https://github.com/cedricziel/assistant/issues/439)) ([8709326](https://github.com/cedricziel/assistant/commit/870932672dfe6dac8e2e3e8d1b97c2f094638749))
* **release:** fix macOS build signing and sandbox for CI ([#436](https://github.com/cedricziel/assistant/issues/436)) ([17029f7](https://github.com/cedricziel/assistant/commit/17029f772cf63f8c203379e61e0f01b33e6bdea9))

## [0.1.95](https://github.com/cedricziel/assistant/compare/v0.1.94...v0.1.95) (2026-04-14)


### Features

* **app:** web login screen with auto-context and logout ([#432](https://github.com/cedricziel/assistant/issues/432)) ([b6ec140](https://github.com/cedricziel/assistant/commit/b6ec140a72a2458cb6fff76dd0a4ca0020fccca2))
* **interface-matrix:** voice and image message support ([#433](https://github.com/cedricziel/assistant/issues/433)) ([8109dda](https://github.com/cedricziel/assistant/commit/8109dda54b2ab47932b5d75bc2da0c3f744a2689))

## [0.1.94](https://github.com/cedricziel/assistant/compare/v0.1.93...v0.1.94) (2026-04-14)


### Features

* **app:** chat message queue and retry ([#424](https://github.com/cedricziel/assistant/issues/424)) ([9e645ee](https://github.com/cedricziel/assistant/commit/9e645eede888d46a4c06099bea8e10a0b742a16d))


### Bug Fixes

* **app:** disable codesign in flutter CI, update macOS bundle ID ([013d2f7](https://github.com/cedricziel/assistant/commit/013d2f7a6475cac9ecba82f29de31c538a6652a2))

## [0.1.93](https://github.com/cedricziel/assistant/compare/v0.1.92...v0.1.93) (2026-04-14)


### Features

* **app:** add context switcher for multi-server support ([cbaa293](https://github.com/cedricziel/assistant/commit/cbaa293dc6b88c4e454159f7be419b561ca126b6))
* **app:** iOS/iPadOS remote-only app support ([#417](https://github.com/cedricziel/assistant/issues/417)) ([203ef6b](https://github.com/cedricziel/assistant/commit/203ef6b16290286b3aaedaa87ec3e559d2669a75))
* **app:** move Contexts to NavigationRail trailing slot ([6676b26](https://github.com/cedricziel/assistant/commit/6676b26db18528e0a085c350bcbfd949e09b7255))
* **app:** move Settings to sticky trailing slot with separator ([e81b072](https://github.com/cedricziel/assistant/commit/e81b07242c3bdba12ff4a97cc4639aa0caf4fac8))


### Bug Fixes

* **app:** make trailing nav section truly sticky by moving outside scroll area ([b3289bd](https://github.com/cedricziel/assistant/commit/b3289bd61b4d7310f7cbdb0c315d36320a4c1809))
* **app:** prevent NavigationRail overflow on short screens ([f986918](https://github.com/cedricziel/assistant/commit/f98691816f1f4ea22011d193c9ed6953385769cf))
* **app:** resolve macOS keychain -34018 error with proper signing setup ([#414](https://github.com/cedricziel/assistant/issues/414)) ([1f40b27](https://github.com/cedricziel/assistant/commit/1f40b27d90bc965f31257cb96a8791d437f0e281))

## [0.1.92](https://github.com/cedricziel/assistant/compare/v0.1.91...v0.1.92) (2026-04-10)


### Bug Fixes

* **ci:** sign embedded Rust binary before notarization ([25697a3](https://github.com/cedricziel/assistant/commit/25697a32ef42665c4f8ba5178a4b1df99a78c75f))

## [0.1.91](https://github.com/cedricziel/assistant/compare/v0.1.90...v0.1.91) (2026-04-10)


### Features

* **app:** mobile-friendly nav with "More" overflow sheet ([#404](https://github.com/cedricziel/assistant/issues/404)) ([68a0d82](https://github.com/cedricziel/assistant/commit/68a0d82bda6531923f5f2d26a734587e8fc90b4b))
* **app:** replace flutter_markdown with flutter_markdown_plus ([#406](https://github.com/cedricziel/assistant/issues/406)) ([ba4d55e](https://github.com/cedricziel/assistant/commit/ba4d55ee4a20b7a07cabc3b5f77d3a371709b2a9))

## [0.1.90](https://github.com/cedricziel/assistant/compare/v0.1.89...v0.1.90) (2026-04-09)


### Features

* **app:** push notifications via VAPID Web Push and flutter_local_notifications ([#402](https://github.com/cedricziel/assistant/issues/402)) ([b596c5e](https://github.com/cedricziel/assistant/commit/b596c5efe32fb685712865f5541b93c21f582280))

## [0.1.89](https://github.com/cedricziel/assistant/compare/v0.1.88...v0.1.89) (2026-04-08)


### Features

* **app:** PWA install prompt ([#400](https://github.com/cedricziel/assistant/issues/400)) ([8ef9606](https://github.com/cedricziel/assistant/commit/8ef9606cb8c04bcdfbf26dbc48d9b7c396670a29))

## [0.1.88](https://github.com/cedricziel/assistant/compare/v0.1.87...v0.1.88) (2026-04-08)


### Features

* comprehensive SSE event streaming for tool calls and turn lifecycle ([a207e37](https://github.com/cedricziel/assistant/commit/a207e375ef1423655087a7963c77c105864eeb56))

## [0.1.87](https://github.com/cedricziel/assistant/compare/v0.1.86...v0.1.87) (2026-04-08)


### Features

* **chat:** render assistant messages as markdown ([eaca94b](https://github.com/cedricziel/assistant/commit/eaca94b5856254da86b7c3070763fe34c4cb35cb))

## [0.1.86](https://github.com/cedricziel/assistant/compare/v0.1.85...v0.1.86) (2026-04-08)


### Features

* **app:** add skill CRUD, workflow CRUD, trace detail, and workflow run detail screens ([10574fe](https://github.com/cedricziel/assistant/commit/10574fea67b87f0a7d009eb45a96a00c1734e04e))


### Bug Fixes

* **web-ui:** apply empty_string_as_none to AnalyticsQueryParams.window ([3899b2b](https://github.com/cedricziel/assistant/commit/3899b2bedffba029478763175b16f235dd2b09bc))
* **web-ui:** tolerate empty-string query params from generated Dart client ([082eeb8](https://github.com/cedricziel/assistant/commit/082eeb8633795a6ea02e1ffda412c492b39c3ec7))

## [0.1.85](https://github.com/cedricziel/assistant/compare/v0.1.84...v0.1.85) (2026-04-07)


### Features

* **personas:** add search/filter to personas list ([122b44e](https://github.com/cedricziel/assistant/commit/122b44e3237bf721ff0817b018b9e63679ea75b2))


### Bug Fixes

* **agents:** guard card parsing with try/catch and fall back to agent ID ([7e01569](https://github.com/cedricziel/assistant/commit/7e01569b8cd767491ed51796b456b0e8cfc48b51))
* **agents:** show skills list from agent card in detail screen ([ffde799](https://github.com/cedricziel/assistant/commit/ffde7993f56a75d0d4e447f0f7bf75adac627423))
* **analytics:** wrap DataTables in horizontal scroll to prevent mobile overflow ([63021fa](https://github.com/cedricziel/assistant/commit/63021fa1cbc5beb9c48cbfb612f559c44e90a6dd))
* **chat:** reduce spacing between consecutive messages from the same sender ([01d4158](https://github.com/cedricziel/assistant/commit/01d4158a043a4ee1d06c48ca0a350dd4e66ffcd5))
* **connection:** add token visibility toggle to authentication field ([eba3d8c](https://github.com/cedricziel/assistant/commit/eba3d8cdad344585401087264cbfc1987d43fc23))
* **logs:** show spinner in search field during debounce window ([4391dfa](https://github.com/cedricziel/assistant/commit/4391dfa53361f611458da40558a4de761b0155f2))
* **logs:** truncate long messages to 2 lines, tap to expand ([c53fcfc](https://github.com/cedricziel/assistant/commit/c53fcfc06ec4897691ce414da80337484278ca57))
* **personas:** improve file slot tile with displayName, amber missing badge, and tooltip ([348d068](https://github.com/cedricziel/assistant/commit/348d0683e58c5859502b4eed59f44c3f4054c461))
* **personas:** show success snackbar after creating a persona ([f0f6434](https://github.com/cedricziel/assistant/commit/f0f6434dfadfe3f5cd2e1097e235e14c40b20ac6))
* **personas:** use monospace font in file editor for readability ([4fafed2](https://github.com/cedricziel/assistant/commit/4fafed278bebe4bdf2c9c3444fe58b678197ae65))
* **skills:** allow description expand-on-tap in list with detail navigation icon ([92cddb6](https://github.com/cedricziel/assistant/commit/92cddb6917905be1689becc32612ceff6afbe861))
* **skills:** show checkmark icon for 2s after copying skill body ([cafa45a](https://github.com/cedricziel/assistant/commit/cafa45a4aff2bc2a112e8b4b626d5c8bd4009ce4))
* **traces:** preserve expanded row state across scroll by lifting to screen level ([88355b6](https://github.com/cedricziel/assistant/commit/88355b63853958666189b5d3805f4e37368d73c3))
* **traces:** reserve fixed height for span detail loading to prevent layout jank ([3bb40db](https://github.com/cedricziel/assistant/commit/3bb40db957b72d378397d57d5acf0668a7bcd9b5))
* **webhooks:** add tooltip explaining what webhook verification does ([f81fa3a](https://github.com/cedricziel/assistant/commit/f81fa3abafa32b3fcb92a91924495f07e14f36b3))
* **webhooks:** require confirmation dialog before rotating webhook secret ([cb96495](https://github.com/cedricziel/assistant/commit/cb9649524f855bf5fb89a430083596594ee0a16f))
* **workflows:** cap displayed runs at 20 with overflow count label ([1999062](https://github.com/cedricziel/assistant/commit/1999062b9056bd1fd42fd8725647cc0c7366603b))
* **workflows:** move active/inactive badge into title row to prevent clipping on narrow screens ([49d941e](https://github.com/cedricziel/assistant/commit/49d941e182a58d67576732be9c16f3a3b379e831))

## [0.1.84](https://github.com/cedricziel/assistant/compare/v0.1.83...v0.1.84) (2026-04-07)


### Features

* **chat:** add stop generation button to cancel in-progress streaming ([a01ef1e](https://github.com/cedricziel/assistant/commit/a01ef1ebac15913f0a6cd095810497121ad41346))
* **ios:** add iOS platform support with Neural Void icon ([#394](https://github.com/cedricziel/assistant/issues/394)) ([05fbf50](https://github.com/cedricziel/assistant/commit/05fbf50abc99d0851f0ccbd83f2f79035e70bdd7))


### Bug Fixes

* **agents:** add services import for Clipboard in agent detail ([1f2b763](https://github.com/cedricziel/assistant/commit/1f2b763a07c691cf1bc5657888e9edc46a332b45))
* **agents:** make agent URL copyable in detail screen ([18a6669](https://github.com/cedricziel/assistant/commit/18a6669f3263795892160109554eebf4e996c788))
* **app:** fix SSE stream type error on iOS (Utf8Decoder → utf8.decode) ([#392](https://github.com/cedricziel/assistant/issues/392)) ([2dff458](https://github.com/cedricziel/assistant/commit/2dff458e5d1f82fffae18bff307519b45e829ca6))
* **chat:** dismiss error banner without clearing conversation messages ([e7cd93d](https://github.com/cedricziel/assistant/commit/e7cd93d16d1d82de0d7e5cad45f2f1e9c84dbc4e))
* **chat:** dismiss keyboard when tapping outside the input field ([969cc59](https://github.com/cedricziel/assistant/commit/969cc59badeb1bb9bc407e661380ae2c0899447e))
* **chat:** require confirmation before deleting a conversation ([33d6e16](https://github.com/cedricziel/assistant/commit/33d6e16c59d83e3d8dcee206798917a6aa53c984))
* **chat:** respect iOS home indicator safe area in input row ([39b0ef9](https://github.com/cedricziel/assistant/commit/39b0ef9410949951f90e4b8ab05c2ff5f2e6ee19))
* **chat:** use fixed max-width for message bubbles instead of screen-width fraction ([e1770b6](https://github.com/cedricziel/assistant/commit/e1770b6e999a78aeaef71d25d4e9723d7d3079ff))
* **connection:** wrap setup screen body in SafeArea ([4ce4440](https://github.com/cedricziel/assistant/commit/4ce444071d495f6ed61336eec6bbf004d5bd6052))
* **logs:** dismiss keyboard when tapping outside the search field ([bd97ba1](https://github.com/cedricziel/assistant/commit/bd97ba169b749736133626def4f10765dbfeb5a0))
* **nav:** wrap wide navigation rail layout in SafeArea ([585aeb5](https://github.com/cedricziel/assistant/commit/585aeb5a364cffca6fe04cdef0a48cbbfa123189))
* **personas:** add SafeArea to file editor body ([7e34b93](https://github.com/cedricziel/assistant/commit/7e34b93ea7fc895e0e2f036e1e93ef5d37040338))
* **personas:** add SafeArea to persona create screen ([fa86b49](https://github.com/cedricziel/assistant/commit/fa86b49789a4aa2232530d044b38ffe157a4421e))
* **personas:** auto-focus ID field and add Cancel button on create screen ([e6a8799](https://github.com/cedricziel/assistant/commit/e6a8799ddb8e5cd852c20cc4b762d6c3c659a559))
* **personas:** warn before discarding unsaved file editor changes ([70b894b](https://github.com/cedricziel/assistant/commit/70b894b60e6d9c94bee226b6311fca0957022f87))
* **skills:** add copy button for skill body content ([d79125e](https://github.com/cedricziel/assistant/commit/d79125e2cfc3b4b3bfd55108747a493d701dd87f))
* **skills:** add missing services import for Clipboard ([44b54bb](https://github.com/cedricziel/assistant/commit/44b54bbbeae6332bb8033ab5d996977e2fc25f14))

## [0.1.83](https://github.com/cedricziel/assistant/compare/v0.1.82...v0.1.83) (2026-04-07)


### Bug Fixes

* **ci:** correct macOS app bundle name in zip command ([960c692](https://github.com/cedricziel/assistant/commit/960c692b994a695aa5654382926a1e616e15a1c9))
* commit podfile.lock ([0e56ce5](https://github.com/cedricziel/assistant/commit/0e56ce539f52225cc3f33d62a3d7b804c5d15b9e))
* **deps:** optimize Rust workspace dependencies ([#391](https://github.com/cedricziel/assistant/issues/391)) ([e0ddb34](https://github.com/cedricziel/assistant/commit/e0ddb3460fa8037ebd0b4fa130adce91d7274789))
* **embedded-server:** guard Platform.isMacOS with kIsWeb to prevent crash on web ([2790094](https://github.com/cedricziel/assistant/commit/27900940be394b509028174cfa605870f232e437))
* **embedded-server:** replace drain&lt;List&lt;int&gt;&gt;() with drain&lt;void&gt;() ([2f42645](https://github.com/cedricziel/assistant/commit/2f42645933af0e93944f46e5879b5db4dcb25d8b))
* **web:** add crossorigin=use-credentials to manifest link ([d9db26a](https://github.com/cedricziel/assistant/commit/d9db26a734e5e98b076082c4819786b83c2aa177))

## [0.1.82](https://github.com/cedricziel/assistant/compare/v0.1.81...v0.1.82) (2026-04-07)


### Bug Fixes

* **app:** sync Flutter app version with release-please and Rust workspace ([#388](https://github.com/cedricziel/assistant/issues/388)) ([ad1f91d](https://github.com/cedricziel/assistant/commit/ad1f91d16bc993bfdc34de2c9408e446b2bff15d))

## [0.1.81](https://github.com/cedricziel/assistant/compare/v0.1.80...v0.1.81) (2026-04-07)


### Features

* **app:** add macOS menu bar tray icon ([#385](https://github.com/cedricziel/assistant/issues/385)) ([5d3ea49](https://github.com/cedricziel/assistant/commit/5d3ea493d2f8d252cd925671562903a67dfc6c6b))
* **app:** Flutter desktop self-update via GitHub Releases ([#386](https://github.com/cedricziel/assistant/issues/386)) ([c740430](https://github.com/cedricziel/assistant/commit/c740430e97a1649c48a39cf79dbb159167ad40a9))
* Flutter cross-platform frontend (web + macOS) ([#374](https://github.com/cedricziel/assistant/issues/374)) ([ef7f09c](https://github.com/cedricziel/assistant/commit/ef7f09c29617364cef5cf5784703615aa48c559a))
* **flutter:** embed assistant binary in macOS app bundle ([#383](https://github.com/cedricziel/assistant/issues/383)) ([4a7aff8](https://github.com/cedricziel/assistant/commit/4a7aff8d45e1ea094fe823377a12cdf782a4bbad))
* migrate to Flutter-only UX with pure REST API backend ([#382](https://github.com/cedricziel/assistant/issues/382)) ([c2bc352](https://github.com/cedricziel/assistant/commit/c2bc352a8dd969fa189f62c24d480df02d8518a5))
* replace heavy SDK deps with thin reqwest/WS messenger clients ([#384](https://github.com/cedricziel/assistant/issues/384)) ([25f3ebf](https://github.com/cedricziel/assistant/commit/25f3ebfdeebe0bcbf9e1b4380cd7b30f0287e0b2))
* **web-ui:** replace HTMX/HTML layer with Flutter SPA frontend ([55449da](https://github.com/cedricziel/assistant/commit/55449da728000ec4b2b95cda4426ce5a8a71e340))


### Bug Fixes

* **ci:** correct release packaging for web UI embedding and macOS bundle ([#387](https://github.com/cedricziel/assistant/issues/387)) ([2912b81](https://github.com/cedricziel/assistant/commit/2912b81d6483a8675cfe5ff85b1e8ab344e02d92))

## [0.1.80](https://github.com/cedricziel/assistant/compare/v0.1.79...v0.1.80) (2026-04-04)


### Bug Fixes

* **interface-slack:** unblock WebSocket reader by spawning heavy work ([#372](https://github.com/cedricziel/assistant/issues/372)) ([9517197](https://github.com/cedricziel/assistant/commit/9517197454708ffa5e89435cbf0c50a3ad64cfab))

## [0.1.79](https://github.com/cedricziel/assistant/compare/v0.1.78...v0.1.79) (2026-04-04)


### Bug Fixes

* **iceberg-exporter:** pass partition key to fix partition validation error ([#369](https://github.com/cedricziel/assistant/issues/369)) ([ee55a04](https://github.com/cedricziel/assistant/commit/ee55a04cb3cd2ed87fbf85abf61f114094b70e86))

## [0.1.78](https://github.com/cedricziel/assistant/compare/v0.1.77...v0.1.78) (2026-04-03)


### Bug Fixes

* **ci:** pass --allow-untrusted to apk index to accept nfpm-built packages ([#367](https://github.com/cedricziel/assistant/issues/367)) ([a72bcf2](https://github.com/cedricziel/assistant/commit/a72bcf254d0189c1901061df9126ed687bc6a0f3))

## [0.1.77](https://github.com/cedricziel/assistant/compare/v0.1.76...v0.1.77) (2026-04-03)


### Features

* **skills:** add rust-dependencies and ci-organization skills ([#365](https://github.com/cedricziel/assistant/issues/365)) ([b48b998](https://github.com/cedricziel/assistant/commit/b48b99866344d9bdcab7420cb5f034e8e6134d99))


### Bug Fixes

* **interface-matrix:** vendor OpenSSL for rusqlite sqlcipher musl cross-build ([#363](https://github.com/cedricziel/assistant/issues/363)) ([0482b80](https://github.com/cedricziel/assistant/commit/0482b805f28d40b4a7582f1abcdc095b1dda4327))

## [0.1.76](https://github.com/cedricziel/assistant/compare/v0.1.75...v0.1.76) (2026-04-03)


### Features

* **interface-slack:** true incremental streaming via token sink ([#359](https://github.com/cedricziel/assistant/issues/359)) ([bd56fe2](https://github.com/cedricziel/assistant/commit/bd56fe25ab2ae124e83268a8c4784f5d71c60dcb))


### Bug Fixes

* **cross:** vendor OpenSSL + fix musl cross-compilation environment ([#362](https://github.com/cedricziel/assistant/issues/362)) ([b69e801](https://github.com/cedricziel/assistant/commit/b69e80179c5ceb7247a936204ccab9772af18fd0))

## [0.1.75](https://github.com/cedricziel/assistant/compare/v0.1.74...v0.1.75) (2026-04-03)


### Features

* **runtime:** cancel in-flight worker turn when submit_turn times out ([#358](https://github.com/cedricziel/assistant/issues/358)) ([f1d6d96](https://github.com/cedricziel/assistant/commit/f1d6d96e75af5fdbb55c01990e7be89f6a3f076f))


### Bug Fixes

* **interface-mattermost:** vendor OpenSSL to fix musl cross-compilation ([#357](https://github.com/cedricziel/assistant/issues/357)) ([dae7df4](https://github.com/cedricziel/assistant/commit/dae7df436a829b19e435dd1fe992496e8a7b794d))

## [0.1.74](https://github.com/cedricziel/assistant/compare/v0.1.73...v0.1.74) (2026-04-03)


### Features

* **runtime:** per-persona turn timeout (default 3 h) ([#355](https://github.com/cedricziel/assistant/issues/355)) ([adf8d4c](https://github.com/cedricziel/assistant/commit/adf8d4c64f18d38dbfa6f8787f98a4afbd41e97f))

## [0.1.73](https://github.com/cedricziel/assistant/compare/v0.1.72...v0.1.73) (2026-04-03)


### Features

* **release:** Alpine APK packages and lean Alpine Docker image ([#352](https://github.com/cedricziel/assistant/issues/352)) ([1b850b4](https://github.com/cedricziel/assistant/commit/1b850b4c2ac17cb7f8504ecba77aef2d40744595))


### Bug Fixes

* **iceberg-exporter:** use '+00:00' timezone to match Iceberg Timestamptz Arrow mapping ([#353](https://github.com/cedricziel/assistant/issues/353)) ([1a76570](https://github.com/cedricziel/assistant/commit/1a7657005c99fdcb813cc75ec5d77985c402d8a4))

## [0.1.72](https://github.com/cedricziel/assistant/compare/v0.1.71...v0.1.72) (2026-03-31)


### Features

* **interface-slack:** stream replies via chat.update placeholder ([#349](https://github.com/cedricziel/assistant/issues/349)) ([b5503db](https://github.com/cedricziel/assistant/commit/b5503db0ff07aa4fde8ba12552db37cd2e23284f))
* **web-ui:** JSON conversation API + Stimulus chat UI migration ([#348](https://github.com/cedricziel/assistant/issues/348)) ([9602bd8](https://github.com/cedricziel/assistant/commit/9602bd8808322b65e2324e7f23022b1a0b69a944))


### Bug Fixes

* **claude:** repair WorktreeCreate hook to correctly create worktrees ([#350](https://github.com/cedricziel/assistant/issues/350)) ([0d32d5c](https://github.com/cedricziel/assistant/commit/0d32d5c8c5f3f7333d695b70805b12e46ce62d38))

## [0.1.71](https://github.com/cedricziel/assistant/compare/v0.1.70...v0.1.71) (2026-03-30)


### Features

* **claude:** add WorktreeCreate hook for web-ui vendoring and shared Cargo target ([#346](https://github.com/cedricziel/assistant/issues/346)) ([683d757](https://github.com/cedricziel/assistant/commit/683d757fb85f4253b188e26247bf310d2c3845ae))
* **web-ui:** query Iceberg Parquet files when exporter = "iceberg" ([#345](https://github.com/cedricziel/assistant/issues/345)) ([f41dd56](https://github.com/cedricziel/assistant/commit/f41dd56c098318a55bddb0bc1bdb0174d027542b))

## [0.1.70](https://github.com/cedricziel/assistant/compare/v0.1.69...v0.1.70) (2026-03-30)


### Features

* **skill:** upgrade claude-code-agent to use native process tool (Phase 3 of [#74](https://github.com/cedricziel/assistant/issues/74)) ([cbec05a](https://github.com/cedricziel/assistant/commit/cbec05a60b75b8b4ef6aa2e5ce57a51c4699a6c1))


### Bug Fixes

* **iceberg-exporter:** derive Arrow schemas from Iceberg schema to embed field IDs ([#343](https://github.com/cedricziel/assistant/issues/343)) ([f7a31e9](https://github.com/cedricziel/assistant/commit/f7a31e99684dd0b488d2cc3332651eb64aed00a9))

## [0.1.69](https://github.com/cedricziel/assistant/compare/v0.1.68...v0.1.69) (2026-03-30)


### Features

* **web-ui:** expose OpenAPI spec and Swagger UI ([#339](https://github.com/cedricziel/assistant/issues/339)) ([9b98d42](https://github.com/cedricziel/assistant/commit/9b98d42cf7c26be6bdc575980fd132b2fdc404e2))

## [0.1.68](https://github.com/cedricziel/assistant/compare/v0.1.67...v0.1.68) (2026-03-30)


### Features

* **observability:** add Apache Iceberg exporter for OTel spans, logs, and metrics ([#338](https://github.com/cedricziel/assistant/issues/338)) ([cc15760](https://github.com/cedricziel/assistant/commit/cc157603db3650365fae8e29682555fb73e5bd4f))


### Bug Fixes

* correct opentelemetry-exporter-iceberg version ([8a1d483](https://github.com/cedricziel/assistant/commit/8a1d4832c6800e540f9a77047dedbf9ac97e34c8))

## [0.1.67](https://github.com/cedricziel/assistant/compare/v0.1.66...v0.1.67) (2026-03-29)


### Features

* **backup:** add backup and restore CLI subcommands ([#330](https://github.com/cedricziel/assistant/issues/330)) ([dec47de](https://github.com/cedricziel/assistant/commit/dec47de1a1289c34b8bf10b747a088e35a87a2fc))

## [0.1.66](https://github.com/cedricziel/assistant/compare/v0.1.65...v0.1.66) (2026-03-29)


### Bug Fixes

* **runtime:** raise OTel log bridge filter from DEBUG to INFO, suppress async_nats/h2/hyper_util ([f47e810](https://github.com/cedricziel/assistant/commit/f47e8102dc2db32ed75bab9a991f751153a68b23))

## [0.1.65](https://github.com/cedricziel/assistant/compare/v0.1.64...v0.1.65) (2026-03-29)


### Features

* **003-skill-management:** skill CRUD, persona access control, and AI generation ([#326](https://github.com/cedricziel/assistant/issues/326)) ([fa9d40a](https://github.com/cedricziel/assistant/commit/fa9d40af4b24c816b22f332704b0f50e9ccce447))

## [0.1.64](https://github.com/cedricziel/assistant/compare/v0.1.63...v0.1.64) (2026-03-29)


### Features

* **observability:** UI improvements for diagnosing silent failures ([#327](https://github.com/cedricziel/assistant/issues/327)) ([7428621](https://github.com/cedricziel/assistant/commit/74286216e7e9dc07431b6a8a5946ffb0f7d8269c))

## [0.1.63](https://github.com/cedricziel/assistant/compare/v0.1.62...v0.1.63) (2026-03-28)


### Features

* **interface-matrix:** add Matrix messaging interface ([#325](https://github.com/cedricziel/assistant/issues/325)) ([57198ca](https://github.com/cedricziel/assistant/commit/57198ca24041b8957fafc43532116d3c57326c7a))
* **web-ui:** persona file editor UI ([#323](https://github.com/cedricziel/assistant/issues/323)) ([f718966](https://github.com/cedricziel/assistant/commit/f718966b1fe3c27a960a43f6f420904ace0e963c))

## [0.1.62](https://github.com/cedricziel/assistant/compare/v0.1.61...v0.1.62) (2026-03-27)


### Bug Fixes

* **cli/runtime:** scheduled tasks silent in orchestrator interface-filtered mode ([#319](https://github.com/cedricziel/assistant/issues/319)) ([d3dc567](https://github.com/cedricziel/assistant/commit/d3dc567c64271d4a815a52516e74b6308c099329))

## [0.1.61](https://github.com/cedricziel/assistant/compare/v0.1.60...v0.1.61) (2026-03-27)


### Bug Fixes

* **cli:** spawn scheduler worker in single-interface modes ([3972b17](https://github.com/cedricziel/assistant/commit/3972b172ef323a52e8bcd8a55e3feb247837a2ca))

## [0.1.60](https://github.com/cedricziel/assistant/compare/v0.1.59...v0.1.60) (2026-03-27)


### Bug Fixes

* **slack:** persist active threads to SQLite so bot responds after restart ([#316](https://github.com/cedricziel/assistant/issues/316)) ([99ba80c](https://github.com/cedricziel/assistant/commit/99ba80cdc7ec80b94a785eb789b12475697a4e9d))

## [0.1.59](https://github.com/cedricziel/assistant/compare/v0.1.58...v0.1.59) (2026-03-26)


### Bug Fixes

* **runtime:** address compaction correctness issues from PR [#313](https://github.com/cedricziel/assistant/issues/313) review ([#314](https://github.com/cedricziel/assistant/issues/314)) ([eacf1c7](https://github.com/cedricziel/assistant/commit/eacf1c710188f90c97c74c1c40782b17a5655d04))

## [0.1.58](https://github.com/cedricziel/assistant/compare/v0.1.57...v0.1.58) (2026-03-26)


### Features

* **runtime:** add context compaction with token-threshold history summarization ([#312](https://github.com/cedricziel/assistant/issues/312)) ([312790f](https://github.com/cedricziel/assistant/commit/312790f3afee13239313b7456590671842ecdbb1))
* **runtime:** add context compaction with token-threshold history summarization ([#313](https://github.com/cedricziel/assistant/issues/313)) ([8dfde7e](https://github.com/cedricziel/assistant/commit/8dfde7eb4592edc18eba9c8aeb76f55c6ed35092))
* **runtime:** index conversation history into memory_chunks after each turn ([#311](https://github.com/cedricziel/assistant/issues/311)) ([ee69a1d](https://github.com/cedricziel/assistant/commit/ee69a1da4c31161a3e698d45a103a76e01a2fcbd))
* **tool-executor:** improve memory-search with query expansion, temporal decay, MMR, and multilingual stop words ([#309](https://github.com/cedricziel/assistant/issues/309)) ([57ceb80](https://github.com/cedricziel/assistant/commit/57ceb80132b7bfbfadb479b0906d7b3f709963bb))

## [0.1.57](https://github.com/cedricziel/assistant/compare/v0.1.56...v0.1.57) (2026-03-26)


### Bug Fixes

* **cli:** spawn interface workers in orchestrator run mode ([#307](https://github.com/cedricziel/assistant/issues/307)) ([1fe6301](https://github.com/cedricziel/assistant/commit/1fe6301ffd2a176a8967dc4f9038debdace08ffd))

## [0.1.56](https://github.com/cedricziel/assistant/compare/v0.1.55...v0.1.56) (2026-03-25)


### Features

* **runtime:** split persona-bound and anonymous subagent execution scope ([#300](https://github.com/cedricziel/assistant/issues/300)) ([8edf21f](https://github.com/cedricziel/assistant/commit/8edf21fa7c4205649d74fb0cb319c77ff4966a3c))


### Bug Fixes

* **runtime:** attribute subagent telemetry to parent persona ([#299](https://github.com/cedricziel/assistant/issues/299)) ([fd7ce44](https://github.com/cedricziel/assistant/commit/fd7ce44c8f5f0a2101121f81394d782cd314539e))
* **runtime:** persist subagent parent lineage from caller context ([#298](https://github.com/cedricziel/assistant/issues/298)) ([ad1ecf5](https://github.com/cedricziel/assistant/commit/ad1ecf57b2a8eb0fb9d259a5e551a7f803b46499))
* **runtime:** scope thinking-step history load to anonymous subagent persona ([#306](https://github.com/cedricziel/assistant/issues/306)) ([9fc036e](https://github.com/cedricziel/assistant/commit/9fc036e385c70975b2edbd2f269a5e47cfb23d8c))
* **storage:** decouple telemetry traces from conversations ([#281](https://github.com/cedricziel/assistant/issues/281)) ([c5b7e14](https://github.com/cedricziel/assistant/commit/c5b7e1418249dbdeb3f6ba71975b51559f32e820))

## [0.1.55](https://github.com/cedricziel/assistant/compare/v0.1.54...v0.1.55) (2026-03-24)


### Bug Fixes

* **release:** trigger release-please ([23725b9](https://github.com/cedricziel/assistant/commit/23725b9928ac188a7027b470be8eae85bdf4cf76))

## [0.1.54](https://github.com/cedricziel/assistant/compare/v0.1.53...v0.1.54) (2026-03-24)


### Bug Fixes

* **release:** install modern protoc in cross aarch64 builds ([#276](https://github.com/cedricziel/assistant/issues/276)) ([fa4ac34](https://github.com/cedricziel/assistant/commit/fa4ac346357370c13c4bdb2360bf5ea4986b7a87))

## [0.1.53](https://github.com/cedricziel/assistant/compare/v0.1.52...v0.1.53) (2026-03-24)


### Features

* **interface-cli:** unify runtime entrypoints and service migration ([#264](https://github.com/cedricziel/assistant/issues/264)) ([f9fe94c](https://github.com/cedricziel/assistant/commit/f9fe94c347f46952f46e93be2ef81be39ed34dbb))

## [0.1.52](https://github.com/cedricziel/assistant/compare/v0.1.51...v0.1.52) (2026-03-24)


### Bug Fixes

* **interface-cli:** prevent duplicate turn consumption in interface modes ([#262](https://github.com/cedricziel/assistant/issues/262)) ([6b2f9f6](https://github.com/cedricziel/assistant/commit/6b2f9f61624ed5effaef900d7c3525cfcb350383))

## [0.1.51](https://github.com/cedricziel/assistant/compare/v0.1.50...v0.1.51) (2026-03-24)


### Features

* **observability:** add submit_turn lifecycle and correlation telemetry ([#259](https://github.com/cedricziel/assistant/issues/259)) ([ab0a005](https://github.com/cedricziel/assistant/commit/ab0a00580b63618be6910e41819207f31bfde3e4))
* **web-ui:** redesign workflow detail and editor navigation ([#260](https://github.com/cedricziel/assistant/issues/260)) ([7825d59](https://github.com/cedricziel/assistant/commit/7825d59ac68d9190ad7f64bfeeb88607c9bde169))

## [0.1.50](https://github.com/cedricziel/assistant/compare/v0.1.49...v0.1.50) (2026-03-23)


### Features

* **web-ui:** make workflow editor mobile-first and Stimulus-driven ([#256](https://github.com/cedricziel/assistant/issues/256)) ([e23450a](https://github.com/cedricziel/assistant/commit/e23450ab6251eb91cc597808cdc1d6af9b47a373))


### Bug Fixes

* **binaries:** add clap version flags to all clap programs ([#254](https://github.com/cedricziel/assistant/issues/254)) ([924aab7](https://github.com/cedricziel/assistant/commit/924aab75ac3698f8f9c6ceebf888ee2ef3e752b3))
* **interface-slack:** align websocket TLS dependency versions ([#257](https://github.com/cedricziel/assistant/issues/257)) ([0e88526](https://github.com/cedricziel/assistant/commit/0e8852642fe083f43791dbd272c76d766f5ddd9f))

## [0.1.49](https://github.com/cedricziel/assistant/compare/v0.1.48...v0.1.49) (2026-03-23)


### Features

* **web-ui:** introduce Stimulus for workflow secret reveal ([#252](https://github.com/cedricziel/assistant/issues/252)) ([754de60](https://github.com/cedricziel/assistant/commit/754de6077297dae0f08304c44c0ade1c8ce00a6c))


### Bug Fixes

* **observability:** propagate root spans across bus and webhook flows ([#250](https://github.com/cedricziel/assistant/issues/250)) ([fff345d](https://github.com/cedricziel/assistant/commit/fff345d9012db93c8359c957c4db9c23f001a665))
* **web-ui:** harden workflow detail UX and mobile navigation ([#253](https://github.com/cedricziel/assistant/issues/253)) ([6b1cf26](https://github.com/cedricziel/assistant/commit/6b1cf2688b657c2a566bc0dc6267575a27f26064))

## [0.1.48](https://github.com/cedricziel/assistant/compare/v0.1.47...v0.1.48) (2026-03-23)


### Bug Fixes

* **observability:** separate service and span names across telemetry ([#247](https://github.com/cedricziel/assistant/issues/247)) ([cde3b18](https://github.com/cedricziel/assistant/commit/cde3b18d6deeafa7d13bbba9abed70821d77af59))
* **web-ui:** follow up PR247 review feedback ([#249](https://github.com/cedricziel/assistant/issues/249)) ([f170099](https://github.com/cedricziel/assistant/commit/f17009974eded36c21b45734ebee34e26ed589d8))
* **web-ui:** restore scrolling on workflow pages ([#245](https://github.com/cedricziel/assistant/issues/245)) ([eb657f4](https://github.com/cedricziel/assistant/commit/eb657f4ccd55f5ba971bb2cd08b701dac58371b4))

## [0.1.47](https://github.com/cedricziel/assistant/compare/v0.1.46...v0.1.47) (2026-03-23)


### Bug Fixes

* **ci:** run smoke tests against GitHub Actions Ollama service ([#243](https://github.com/cedricziel/assistant/issues/243)) ([60e4abd](https://github.com/cedricziel/assistant/commit/60e4abd073187c3c37efbb1351a1a11651d03b9c))
* **web-ui:** harden responsive navigation and accessibility ([#241](https://github.com/cedricziel/assistant/issues/241)) ([e79bd5b](https://github.com/cedricziel/assistant/commit/e79bd5b11661b09041e5f2603705095e62af5a1e))

## [0.1.46](https://github.com/cedricziel/assistant/compare/v0.1.45...v0.1.46) (2026-03-22)


### Features

* **web-ui:** redesign workflow form for desktop split layout ([#235](https://github.com/cedricziel/assistant/issues/235)) ([b2d1c21](https://github.com/cedricziel/assistant/commit/b2d1c214f2c6846a5c62f670d9b021455bf24591))


### Bug Fixes

* **release:** install protoc in aarch64 cross pre-build ([#232](https://github.com/cedricziel/assistant/issues/232)) ([1596a47](https://github.com/cedricziel/assistant/commit/1596a4767f5053f08880ae92e3d6f262b12c7ed6))
* **storage:** make agent-scope migrations sqlite-safe ([#233](https://github.com/cedricziel/assistant/issues/233)) ([2a7b5f4](https://github.com/cedricziel/assistant/commit/2a7b5f4d43244c27336192f87a21786e9866d1c1))

## [0.1.45](https://github.com/cedricziel/assistant/compare/v0.1.44...v0.1.45) (2026-03-22)


### Bug Fixes

* **cli:** enable clap env attribute support ([0949a4e](https://github.com/cedricziel/assistant/commit/0949a4e01fa761e2d187fc9c87ff1874fdbefdd7))

## [0.1.44](https://github.com/cedricziel/assistant/compare/v0.1.43...v0.1.44) (2026-03-22)


### Features

* **workflows:** add loop-enabled workflow graph management ([#228](https://github.com/cedricziel/assistant/issues/228)) ([fe883e5](https://github.com/cedricziel/assistant/commit/fe883e517e096c46701a4c60077bbfee563ce195))

## [0.1.43](https://github.com/cedricziel/assistant/compare/v0.1.42...v0.1.43) (2026-03-22)


### Features

* **runtime:** introduce multi-agent contexts with scoped runtime and web UI ([#227](https://github.com/cedricziel/assistant/issues/227)) ([f3226b1](https://github.com/cedricziel/assistant/commit/f3226b14aa8aa0b5d189f8582499811928d6da8a))
* **web-ui:** add health and readiness endpoints ([#225](https://github.com/cedricziel/assistant/issues/225)) ([786ac5c](https://github.com/cedricziel/assistant/commit/786ac5c33273321af4ee0ca2020eb12e4dc395d7))

## [0.1.42](https://github.com/cedricziel/assistant/compare/v0.1.41...v0.1.42) (2026-03-20)


### Features

* add NATS JetStream message bus backend ([#223](https://github.com/cedricziel/assistant/issues/223)) ([9cd2c31](https://github.com/cedricziel/assistant/commit/9cd2c317e720c6d30a5e948233e392bed4e7b61c))

## [0.1.41](https://github.com/cedricziel/assistant/compare/v0.1.40...v0.1.41) (2026-03-16)


### Miscellaneous Chores

* release 0.1.41 ([e0853e1](https://github.com/cedricziel/assistant/commit/e0853e114970732ffe918b7c1ff67fc0ec16622b))

## [0.1.40](https://github.com/cedricziel/assistant/compare/v0.1.39...v0.1.40) (2026-03-13)


### Features

* integrate external MCP servers as tool sources ([#195](https://github.com/cedricziel/assistant/issues/195)) ([8eab50e](https://github.com/cedricziel/assistant/commit/8eab50e1acc339994646ce2592cd6dbd0e2eb2a4))
* **interface-nextcloud:** add Nextcloud Talk webhook-based bot interface ([#196](https://github.com/cedricziel/assistant/issues/196)) ([ec98096](https://github.com/cedricziel/assistant/commit/ec9809672937e7b9eafe110f0ad59b21625b7e1d))


### Bug Fixes

* **cli:** spawn turn worker in standalone interface modes ([#204](https://github.com/cedricziel/assistant/issues/204)) ([d2104d3](https://github.com/cedricziel/assistant/commit/d2104d35f5a06dcf699ebb78d5ed3daea0f8904c))
* **llm:** make retry config injectable and lower default from 20 to 3 ([#207](https://github.com/cedricziel/assistant/issues/207)) ([4dca418](https://github.com/cedricziel/assistant/commit/4dca418f3398577797d561a3a59a6a053a3b6cab))
* **mcp-client:** address CodeRabbit review round 2 ([#205](https://github.com/cedricziel/assistant/issues/205)) ([a036bf0](https://github.com/cedricziel/assistant/commit/a036bf0a49e7f40750664ee4685b71201054fb28))
* patch nextcloud version ([#208](https://github.com/cedricziel/assistant/issues/208)) ([daa8dd9](https://github.com/cedricziel/assistant/commit/daa8dd97368ccfef12f0fb0e8f076f8c4edbe6ae))
* **slack:** only respond in threads where the bot was @-mentioned ([#206](https://github.com/cedricziel/assistant/issues/206)) ([7b174e9](https://github.com/cedricziel/assistant/commit/7b174e92f3da6ce9e011ed22885fcc8793aab52b))

## [0.1.39](https://github.com/cedricziel/assistant/compare/v0.1.38...v0.1.39) (2026-03-05)


### Features

* add current timestamp to system prompt ([#193](https://github.com/cedricziel/assistant/issues/193)) ([e9c9db8](https://github.com/cedricziel/assistant/commit/e9c9db8a4a6c92ef86255573de72c26e8c94d329))

## [0.1.38](https://github.com/cedricziel/assistant/compare/v0.1.37...v0.1.38) (2026-03-05)


### Features

* **llm:** increase default retry to 20 attempts with 60s max delay ([de7c625](https://github.com/cedricziel/assistant/commit/de7c625114a99c33be7f20ea1e20d72d134471fc))

## [0.1.37](https://github.com/cedricziel/assistant/compare/v0.1.36...v0.1.37) (2026-03-05)


### Bug Fixes

* **ci:** include both amd64 and arm64 debs in APT Packages index ([d375a1b](https://github.com/cedricziel/assistant/commit/d375a1b2431981a396af050bc6a32293a285a963))

## [0.1.36](https://github.com/cedricziel/assistant/compare/v0.1.35...v0.1.36) (2026-03-05)


### Features

* **runtime:** re-implement memory indexer ([#188](https://github.com/cedricziel/assistant/issues/188)) ([97d9016](https://github.com/cedricziel/assistant/commit/97d90163ba1c90424aa35c487148000c0f4da8b8))

## [0.1.35](https://github.com/cedricziel/assistant/compare/v0.1.34...v0.1.35) (2026-03-04)


### Features

* **llm:** add retry with exponential backoff for transient API errors ([#186](https://github.com/cedricziel/assistant/issues/186)) ([088a0c1](https://github.com/cedricziel/assistant/commit/088a0c17f7c31dd6e6f220d00700a21f6385693b)), closes [#183](https://github.com/cedricziel/assistant/issues/183)


### Bug Fixes

* **otel-exporter-sqlite:** provide Tokio context for batch processor threads ([#184](https://github.com/cedricziel/assistant/issues/184)) ([f635b3c](https://github.com/cedricziel/assistant/commit/f635b3c082f3afad7fbb9e1a6e2539b0f22923bd))

## [0.1.34](https://github.com/cedricziel/assistant/compare/v0.1.33...v0.1.34) (2026-03-02)


### Bug Fixes

* **ci:** use force-with-lease for gh-pages deploy safety ([#181](https://github.com/cedricziel/assistant/issues/181)) ([26f63cf](https://github.com/cedricziel/assistant/commit/26f63cfe0fbefcc925676cdb0c2f2bbe872a3b06))

## [0.1.33](https://github.com/cedricziel/assistant/compare/v0.1.32...v0.1.33) (2026-03-02)


### Bug Fixes

* **transcription:** log file magic bytes and preserve input on failure ([#178](https://github.com/cedricziel/assistant/issues/178)) ([8258766](https://github.com/cedricziel/assistant/commit/825876694f0d5d8588a4248d227a7c6decb7e776))

## [0.1.32](https://github.com/cedricziel/assistant/compare/v0.1.31...v0.1.32) (2026-03-02)


### Bug Fixes

* **transcription:** improve error logging for audio conversion failures ([#176](https://github.com/cedricziel/assistant/issues/176)) ([23b34c6](https://github.com/cedricziel/assistant/commit/23b34c601c768614abd404299be4144a3f92d143))

## [0.1.31](https://github.com/cedricziel/assistant/compare/v0.1.30...v0.1.31) (2026-03-02)


### Bug Fixes

* **slack:** set presence on every reconnect so bot appears online ([#172](https://github.com/cedricziel/assistant/issues/172)) ([21fc06d](https://github.com/cedricziel/assistant/commit/21fc06d1e1aa27fb8f35d4bad6cf7b068a73ec3d))
* **transcription:** use atomic nonce for unique temp file names ([#175](https://github.com/cedricziel/assistant/issues/175)) ([4e21274](https://github.com/cedricziel/assistant/commit/4e21274b2904b8b6827a6e49e099e61f37c1a60f))

## [0.1.30](https://github.com/cedricziel/assistant/compare/v0.1.29...v0.1.30) (2026-03-02)


### Features

* **runtime:** extract shared helpers and decompose ReAct loops ([#164](https://github.com/cedricziel/assistant/issues/164)) ([080b427](https://github.com/cedricziel/assistant/commit/080b427c304b5a9ffa87fc1f5be7e2508ac55db6))


### Bug Fixes

* **runtime:** persist subagent thinking steps to DB ([#167](https://github.com/cedricziel/assistant/issues/167)) ([92e1ab0](https://github.com/cedricziel/assistant/commit/92e1ab0d51ab862ee61ebdae100c989489545f74))
* **runtime:** record max_iterations error in metrics ([#169](https://github.com/cedricziel/assistant/issues/169)) ([f8cdd46](https://github.com/cedricziel/assistant/commit/f8cdd4677baefa2bfe5b8ea5178facb065ce1ff5))
* **runtime:** use tokio::fs for BOOT.md and HEARTBEAT.md reads ([#170](https://github.com/cedricziel/assistant/issues/170)) ([9b39de5](https://github.com/cedricziel/assistant/commit/9b39de5501eff5be94e86a406c23e7cabc438235))

## [0.1.29](https://github.com/cedricziel/assistant/compare/v0.1.28...v0.1.29) (2026-03-02)


### Features

* **deps:** upgrade opentelemetry 0.24 to 0.31 and related crates ([#145](https://github.com/cedricziel/assistant/issues/145)) ([c08f192](https://github.com/cedricziel/assistant/commit/c08f1926be0b8c18a0e8e47b660ad78a33efadfd))
* **skills:** sync embedded builtin skills to disk on startup ([#140](https://github.com/cedricziel/assistant/issues/140)) ([ca5c9cf](https://github.com/cedricziel/assistant/commit/ca5c9cfd7a997e8ad831e396154278ea6bcc5b5c)), closes [#81](https://github.com/cedricziel/assistant/issues/81)


### Bug Fixes

* **storage:** set global PRAGMA busy_timeout to avoid SQLITE_BUSY ([#152](https://github.com/cedricziel/assistant/issues/152)) ([09e9cb3](https://github.com/cedricziel/assistant/commit/09e9cb315220b3b708460b392a062ebc1b02b6c8))


### Performance Improvements

* **storage:** wrap OTel SQLite exporters in batch transactions ([#151](https://github.com/cedricziel/assistant/issues/151)) ([8ec7a28](https://github.com/cedricziel/assistant/commit/8ec7a283ceac3d3211eee593d0577bf67bd2ef87))

## [0.1.28](https://github.com/cedricziel/assistant/compare/v0.1.27...v0.1.28) (2026-03-01)


### Features

* **skills:** expose compatibility field in list-skills and declare requirements ([#138](https://github.com/cedricziel/assistant/issues/138)) ([f1b62ff](https://github.com/cedricziel/assistant/commit/f1b62ff9aa696ce8c6ff51b151966d1bd9758679))
* **transcription:** Add audio format conversion for Deepgram ([#139](https://github.com/cedricziel/assistant/issues/139)) ([b151736](https://github.com/cedricziel/assistant/commit/b1517367029c161d3d66da9182bcd19855dbf661))


### Bug Fixes

* **runtime:** replace tracing .enter() guards with .instrument() in async code ([#132](https://github.com/cedricziel/assistant/issues/132)) ([21206a2](https://github.com/cedricziel/assistant/commit/21206a2164c7462c58042aefd66a00ad4444742b)), closes [#116](https://github.com/cedricziel/assistant/issues/116)

## [0.1.27](https://github.com/cedricziel/assistant/compare/v0.1.26...v0.1.27) (2026-03-01)


### Features

* add voice message transcription (Whisper, Ollama, Deepgram) ([#131](https://github.com/cedricziel/assistant/issues/131)) ([9610c0d](https://github.com/cedricziel/assistant/commit/9610c0d7fe0f335875d9576a346aeee9f65b6ebb))
* **provider-openai,provider-moonshot:** add hosted web search support ([#126](https://github.com/cedricziel/assistant/issues/126)) ([a90de0a](https://github.com/cedricziel/assistant/commit/a90de0a26fe8af1cdcf210b83e365b5b1a6490f2))
* **provider-openai:** migrate from Chat Completions to Responses API ([#128](https://github.com/cedricziel/assistant/issues/128)) ([89eeffb](https://github.com/cedricziel/assistant/commit/89eeffbe4772565d83f28a8ec7786e89ff10a59f))


### Bug Fixes

* **runtime:** scope turn workers by interface to prevent cross-service theft ([#130](https://github.com/cedricziel/assistant/issues/130)) ([9b672b2](https://github.com/cedricziel/assistant/commit/9b672b2b6d405dee7264fe49dd293c6d91acdfeb))

## [0.1.26](https://github.com/cedricziel/assistant/compare/v0.1.25...v0.1.26) (2026-03-01)


### Features

* **provider-moonshot:** add Moonshot AI (Kimi) LLM provider ([#124](https://github.com/cedricziel/assistant/issues/124)) ([0c438ed](https://github.com/cedricziel/assistant/commit/0c438ed4b84ece11fe1114f82f871f74500ff718))


### Bug Fixes

* **storage:** cast metric aggregations to REAL for sqlx f64 decoding ([3194520](https://github.com/cedricziel/assistant/commit/31945205b355a0c0d78f6ca0df95ab51f472d789))

## [0.1.25](https://github.com/cedricziel/assistant/compare/v0.1.24...v0.1.25) (2026-03-01)


### Bug Fixes

* **ci:** add make vendor to release build workflow ([38aba3d](https://github.com/cedricziel/assistant/commit/38aba3d1aa08659c2e68e31a41d606922012d3ec))

## [0.1.24](https://github.com/cedricziel/assistant/compare/v0.1.23...v0.1.24) (2026-03-01)


### Features

* **web-ui:** route chat through Orchestrator for full assistant capabilities ([#121](https://github.com/cedricziel/assistant/issues/121)) ([7aabc85](https://github.com/cedricziel/assistant/commit/7aabc850b84ca38574fd96d1bcd59a7a3198d656))


### Bug Fixes

* **ci:** never cancel in-progress CI runs on main ([ac76ebf](https://github.com/cedricziel/assistant/commit/ac76ebfe6f4bfcefff49e58774ad22f23aa39e6d))
* **web-ui:** increase screenshot diff tolerance to 5% for cross-platform fonts ([969bf4a](https://github.com/cedricziel/assistant/commit/969bf4a122b498a24dfc75127034ac2b9a759a82))

## [0.1.23](https://github.com/cedricziel/assistant/compare/v0.1.22...v0.1.23) (2026-02-28)


### Bug Fixes

* **upload:** replace content_base64 with path param to prevent binary data in LLM context ([#118](https://github.com/cedricziel/assistant/issues/118)) ([84f08c6](https://github.com/cedricziel/assistant/commit/84f08c6b87786126514a5eb5beea7ccaac2427a0))

## [0.1.22](https://github.com/cedricziel/assistant/compare/v0.1.21...v0.1.22) (2026-02-28)


### Features

* **llm:** add dedicated embedding provider with Voyage AI support ([#109](https://github.com/cedricziel/assistant/issues/109)) ([b71ff13](https://github.com/cedricziel/assistant/commit/b71ff137b8d929159b3cd7af23e2e5dd19d9a9c7))
* **provider-openai:** add OpenAI LLM provider with API key and OAuth PKCE auth ([#105](https://github.com/cedricziel/assistant/issues/105)) ([af44f8a](https://github.com/cedricziel/assistant/commit/af44f8a7609c9bc9cbdec3042cc9ca97f633ba3c))
* **web-ui:** add PWA support for installable offline-capable app ([#112](https://github.com/cedricziel/assistant/issues/112)) ([395db47](https://github.com/cedricziel/assistant/commit/395db47b4647ed27c5ed63fc5809dfcb90ef1efb))
* **web-ui:** chat interface with LLM streaming and Askama template migration ([#107](https://github.com/cedricziel/assistant/issues/107)) ([e0de5b9](https://github.com/cedricziel/assistant/commit/e0de5b94866b399577dabd12a49438e0a192c399))


### Bug Fixes

* **interface-slack:** strip cite tags and convert markdown tables in mrkdwn output ([#108](https://github.com/cedricziel/assistant/issues/108)) ([b88a93b](https://github.com/cedricziel/assistant/commit/b88a93b2596073791d16e1494d8349719cdd04a6))
* truncate bash output and increase turn timeout ([#110](https://github.com/cedricziel/assistant/issues/110)) ([67a1327](https://github.com/cedricziel/assistant/commit/67a132729b971f070d2cac62c082001da10539e3))

## [0.1.21](https://github.com/cedricziel/assistant/compare/v0.1.20...v0.1.21) (2026-02-28)


### Features

* **web-ui:** add --no-secure-cookie flag for plain HTTP on non-loopback ([#103](https://github.com/cedricziel/assistant/issues/103)) ([901db66](https://github.com/cedricziel/assistant/commit/901db660b79d7baa46972402639b5996c0b4b622))

## [0.1.20](https://github.com/cedricziel/assistant/compare/v0.1.19...v0.1.20) (2026-02-28)


### Bug Fixes

* **ci:** build and ship assistant-web-ui binary in release ([#101](https://github.com/cedricziel/assistant/issues/101)) ([06c55cc](https://github.com/cedricziel/assistant/commit/06c55cc9eeca9e860b4275900671fc54903e3889))

## [0.1.19](https://github.com/cedricziel/assistant/compare/v0.1.18...v0.1.19) (2026-02-28)


### Bug Fixes

* **packaging:** correct web-ui binary name and add EnvironmentFile ([#99](https://github.com/cedricziel/assistant/issues/99)) ([5848347](https://github.com/cedricziel/assistant/commit/58483474330008b66d8aade75abf1ad43ec13bdb))

## [0.1.18](https://github.com/cedricziel/assistant/compare/v0.1.17...v0.1.18) (2026-02-27)


### Features

* **web-ui:** add token-based authentication ([#98](https://github.com/cedricziel/assistant/issues/98)) ([bf479d4](https://github.com/cedricziel/assistant/commit/bf479d4fcd34c25f4059455a4c26018454ebe718))
* **web-ui:** add webhook management with HMAC-SHA256 verification ([#95](https://github.com/cedricziel/assistant/issues/95)) ([0d3af9b](https://github.com/cedricziel/assistant/commit/0d3af9b2fb27e9ecaa8c457d86953d3b6bbd413c))

## [0.1.17](https://github.com/cedricziel/assistant/compare/v0.1.16...v0.1.17) (2026-02-27)


### Features

* **skill:** add coding-agent skill for multi-agent background orchestration ([#92](https://github.com/cedricziel/assistant/issues/92)) ([60d73c8](https://github.com/cedricziel/assistant/commit/60d73c847f53b2e766f5909dbaf0c53fedfd08a7))
* **skills:** add playwright-cli skill ([#70](https://github.com/cedricziel/assistant/issues/70)) ([4c48d9c](https://github.com/cedricziel/assistant/commit/4c48d9c947130b2269b32737d72fe493038be212))
* **slack:** add listen mode to control which messages the bot reacts to ([#93](https://github.com/cedricziel/assistant/issues/93)) ([3cea363](https://github.com/cedricziel/assistant/commit/3cea363cd85972dbd3e677b5fc685d18a4de8b0a))
* **tool-executor:** add native process tool for background process management ([#88](https://github.com/cedricziel/assistant/issues/88)) ([0ca39c6](https://github.com/cedricziel/assistant/commit/0ca39c62df3387b01baa8ca974ea532b37907167))


### Bug Fixes

* **skill:** use stdin for prompt delivery to avoid shell escaping issues ([#86](https://github.com/cedricziel/assistant/issues/86)) ([c3757dd](https://github.com/cedricziel/assistant/commit/c3757dd8ae9fb7d318ad1a806af72a243b1b327b))

## [0.1.16](https://github.com/cedricziel/assistant/compare/v0.1.15...v0.1.16) (2026-02-27)


### Features

* add A2A protocol support with agent management UI ([#69](https://github.com/cedricziel/assistant/issues/69)) ([58c68e5](https://github.com/cedricziel/assistant/commit/58c68e556f263ee9359f890959d4d27da2abf8b3))
* add OpenTelemetry metrics with SQLite persistence and analytics dashboard ([#76](https://github.com/cedricziel/assistant/issues/76)) ([6d1364c](https://github.com/cedricziel/assistant/commit/6d1364c5bbd206ff73c3da273b0ece8362d77b3a))
* **skill:** add claude-code-agent skill with async tmux support ([#75](https://github.com/cedricziel/assistant/issues/75)) ([4a052a1](https://github.com/cedricziel/assistant/commit/4a052a147b68a572c62581a5fdb466039703b9f3))


### Bug Fixes

* sync Cargo.lock versions for a2a crates after release bump ([d0dd77e](https://github.com/cedricziel/assistant/commit/d0dd77e50ac60451503944655022643c7cfffaf8))
* use literal version strings in a2a crates for release-please compatibility ([#84](https://github.com/cedricziel/assistant/issues/84)) ([7231c50](https://github.com/cedricziel/assistant/commit/7231c5022081761ba5d555f7aee3d3248f5c4331))

## [0.1.15](https://github.com/cedricziel/assistant/compare/v0.1.14...v0.1.15) (2026-02-26)


### Features

* add subagent support with tool filtering, lifecycle tracking, and OTel observability ([#67](https://github.com/cedricziel/assistant/issues/67)) ([dba4255](https://github.com/cedricziel/assistant/commit/dba4255c7d57638fa30714bff8d99f01f3058e4c))

## [0.1.14](https://github.com/cedricziel/assistant/compare/v0.1.13...v0.1.14) (2026-02-26)


### Bug Fixes

* **cli:** spawn scheduler before interface branches so all modes get scheduled tasks ([#65](https://github.com/cedricziel/assistant/issues/65)) ([be929fb](https://github.com/cedricziel/assistant/commit/be929fb62cdf821d8df4c57e668092d6d27b2c8a))

## [0.1.13](https://github.com/cedricziel/assistant/compare/v0.1.12...v0.1.13) (2026-02-26)


### Features

* add durable topic-based message bus for inter-component communication ([#63](https://github.com/cedricziel/assistant/issues/63)) ([dd6a520](https://github.com/cedricziel/assistant/commit/dd6a52004206ab08843817089e4326f1a55af772))

## [0.1.12](https://github.com/cedricziel/assistant/compare/v0.1.11...v0.1.12) (2026-02-26)


### Features

* **core:** extract memory templates to .md files, add TOOLS/BOOTSTRAP/HEARTBEAT/BOOT ([#60](https://github.com/cedricziel/assistant/issues/60)) ([0837a23](https://github.com/cedricziel/assistant/commit/0837a23515dc60842ca7503a1e1d47c70c24c2d1))


### Bug Fixes

* **packaging:** use /run/systemd/users instead of loginctl for service restart ([#58](https://github.com/cedricziel/assistant/issues/58)) ([d4ff032](https://github.com/cedricziel/assistant/commit/d4ff032460acc6eb04b9ff72d9878a6dc9dc2db3))
* **slack,mattermost:** handle whitespace, no-pad, and data-URI in base64 uploads ([#62](https://github.com/cedricziel/assistant/issues/62)) ([7f753ff](https://github.com/cedricziel/assistant/commit/7f753ff297ae8d9828d90c980a6173256884f680))

## [0.1.11](https://github.com/cedricziel/assistant/compare/v0.1.10...v0.1.11) (2026-02-26)


### Features

* **tool-executor:** add memory-append builtin tool ([#55](https://github.com/cedricziel/assistant/issues/55)) ([4bf16ed](https://github.com/cedricziel/assistant/commit/4bf16eda5f63f6b30086b3d50a5c357f5d99c312))

## [0.1.10](https://github.com/cedricziel/assistant/compare/v0.1.9...v0.1.10) (2026-02-26)


### Features

* add attachment/file sending support across all interfaces ([#56](https://github.com/cedricziel/assistant/issues/56)) ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **cli:** deliver file attachments from tool outputs to disk ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **core:** add Attachment type and attachment support to ToolOutput ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **mattermost:** add file upload tool with multipart support ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **runtime:** collect attachments from tool outputs and add error recovery ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **slack:** add binary/base64 upload support to upload tool ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))


### Bug Fixes

* **runtime:** prevent empty FinalAnswer from poisoning conversation history ([e5ae6f1](https://github.com/cedricziel/assistant/commit/e5ae6f14a42fc5b60bc176c82ee2238a41a54ea2))
* **runtime:** prevent empty FinalAnswer from poisoning conversation history ([#53](https://github.com/cedricziel/assistant/issues/53)) ([e11cf60](https://github.com/cedricziel/assistant/commit/e11cf60dc3851f06ff44e9f4afd68d3f8950e082))

## [0.1.9](https://github.com/cedricziel/assistant/compare/v0.1.8...v0.1.9) (2026-02-25)


### Features

* **runtime:** add sysiphos.heartbeat root span to heartbeat traces ([#50](https://github.com/cedricziel/assistant/issues/50)) ([b468fb9](https://github.com/cedricziel/assistant/commit/b468fb9c90fff007f9784bf98baf105e0647e85a))


### Bug Fixes

* **packaging:** restart services on upgrade instead of leaving them dead ([#52](https://github.com/cedricziel/assistant/issues/52)) ([d61c1c1](https://github.com/cedricziel/assistant/commit/d61c1c171d255f601e0bea31b676cd20af0d18b4))

## [0.1.8](https://github.com/cedricziel/assistant/compare/v0.1.7...v0.1.8) (2026-02-25)


### Features

* **scheduler:** add cancel-task, list-tasks tools and one-shot scheduling ([#49](https://github.com/cedricziel/assistant/issues/49)) ([a9f84aa](https://github.com/cedricziel/assistant/commit/a9f84aa0ba878b705d6604ace771bf12b1118d8a))
* **slack:** receive file attachments with vision support ([#48](https://github.com/cedricziel/assistant/issues/48)) ([fc3fe5b](https://github.com/cedricziel/assistant/commit/fc3fe5bf8ed4fdb6ac2aa2b35d8cc3c3b28f825b))


### Bug Fixes

* **packaging:** use Restart=always so services recover after self-update ([#46](https://github.com/cedricziel/assistant/issues/46)) ([df4c964](https://github.com/cedricziel/assistant/commit/df4c9645937d807429f7b11d487865e574d1d541))

## [0.1.7](https://github.com/cedricziel/assistant/compare/v0.1.6...v0.1.7) (2026-02-25)


### Features

* add OTel log ingestion pipeline with web UI ([#44](https://github.com/cedricziel/assistant/issues/44)) ([0315aa3](https://github.com/cedricziel/assistant/commit/0315aa3d9496e1e9a5a03d00d19c5f91da3ad369))
* **interface-slack:** queue indicator and message stacking for Slack threads ([#42](https://github.com/cedricziel/assistant/issues/42)) ([8bd59a0](https://github.com/cedricziel/assistant/commit/8bd59a0d928070ecaac94ef09b7ece30f5e00331))


### Bug Fixes

* **runtime:** reject end_turn when LLM skips reply in messaging interfaces ([#45](https://github.com/cedricziel/assistant/issues/45)) ([c077b30](https://github.com/cedricziel/assistant/commit/c077b30dc296805b99870b1802691294ba2ba33d))

## [0.1.6](https://github.com/cedricziel/assistant/compare/v0.1.5...v0.1.6) (2026-02-25)


### Features

* add otel tracng ([9972d42](https://github.com/cedricziel/assistant/commit/9972d4205578370667a47fdfd4e0d361152c2027))
* **anthropic:** expose hosted web fetch tool ([40eb8ef](https://github.com/cedricziel/assistant/commit/40eb8ef8f4c8a673f25c1079093d70bef4b34581))
* **anthropic:** wire hosted web search tool ([e21bbf0](https://github.com/cedricziel/assistant/commit/e21bbf02afb0306dc73b2e14370b68ecbef3632e))
* **core:** add AGENTS.md — session startup ritual and memory discipline ([5e15f01](https://github.com/cedricziel/assistant/commit/5e15f0195069af983fb688d20e9019eb7393acef))
* **interface-slack:** add 7 ambient Slack tools and fix thinking responses ([e533c83](https://github.com/cedricziel/assistant/commit/e533c830909683aab7904472ff2aeb9c0d329f66))
* **llm:** add provider metadata to LlmProvider trait ([552c42c](https://github.com/cedricziel/assistant/commit/552c42c58c4d4ad69038fe896f2f5f9d0bc43618))
* **llm:** add response metadata to LlmResponse ([c6f1550](https://github.com/cedricziel/assistant/commit/c6f15504559eae1d598375bc83bc612d551510b7))
* **observability:** add otel spans and trace UI ([141294b](https://github.com/cedricziel/assistant/commit/141294b10e032866c26e2f4055de2700c8160a78))
* **provider-anthropic:** add Anthropic Claude provider ([1d264c2](https://github.com/cedricziel/assistant/commit/1d264c2aed0a0fdbf8ba8613f006f9411ebde5af))
* redesign trace analytics ui ([c523298](https://github.com/cedricziel/assistant/commit/c52329889059b03f696e1a443d12a176e1227db8))
* **refactor:** separate Skills (knowledge) from Tools (executables) ([#36](https://github.com/cedricziel/assistant/issues/36)) ([fc81988](https://github.com/cedricziel/assistant/commit/fc81988d57f1f3a41a22f3d42fea67da72ec2cc8))
* **runtime:** add opt-in GenAI content capture on spans ([50eca82](https://github.com/cedricziel/assistant/commit/50eca8258c7d06d9422acfeb11b4d733fbfd8335))
* **runtime:** align spans with OTel GenAI semantic conventions ([77ddcdc](https://github.com/cedricziel/assistant/commit/77ddcdc66455fb268e2631c5561f1c071fc069a7))
* **runtime:** enrich self-analyze with token usage data ([27eea5a](https://github.com/cedricziel/assistant/commit/27eea5a8d3deae006e3f3a081fb3d1055f799b48))
* **runtime:** propagate OTel trace context across conversation turns ([b2bfaa4](https://github.com/cedricziel/assistant/commit/b2bfaa4c7c1975de789d75ae8bee785c66791ca1))
* **runtime:** raise default max_iterations to 80 ([d8ee35d](https://github.com/cedricziel/assistant/commit/d8ee35d5caefb4f1e478ecd8d665523f50f0a375))
* **signal:** propagate OTel trace context across conversation turns ([e668253](https://github.com/cedricziel/assistant/commit/e6682538b6863bb56ac230b2fab4ff5cc05e52a1))
* **skills:** auto-discover external skill folders ([5e15f01](https://github.com/cedricziel/assistant/commit/5e15f0195069af983fb688d20e9019eb7393acef))
* **skills:** enrich metadata parsing and surface available skills ([e5aa782](https://github.com/cedricziel/assistant/commit/e5aa7825f33191680569366f236893505539cb0c))
* **slack:** treat reactions as turns ([a4148b9](https://github.com/cedricziel/assistant/commit/a4148b98f5ec9c9583b9b530b887449dc9b7cc4c))
* **storage:** add token usage columns to distributed_traces ([a6e763a](https://github.com/cedricziel/assistant/commit/a6e763aba9bae6dcce7d2e89202639e8159ccbaf))
* **ui:** add web trace viewer ([eb41f9c](https://github.com/cedricziel/assistant/commit/eb41f9cbff151dca2ff769e42edbbe65db680b8e))
* **web-ui:** redesign trace analytics UI ([4857a9f](https://github.com/cedricziel/assistant/commit/4857a9f210769064df8b7f44be3fde62521d1e4a))


### Bug Fixes

* **ci:** use inline version strings for release-please compatibility ([#39](https://github.com/cedricziel/assistant/issues/39)) ([f3e3ed9](https://github.com/cedricziel/assistant/commit/f3e3ed95e2229b347679fb530d600e2988c50218))
* **core:** fix SOUL.md memory instructions — remove phantom memory-save tool ([5e15f01](https://github.com/cedricziel/assistant/commit/5e15f0195069af983fb688d20e9019eb7393acef))
* **core:** fix SOUL.md memory instructions — remove phantom memory-save tool ([#37](https://github.com/cedricziel/assistant/issues/37)) ([5e15f01](https://github.com/cedricziel/assistant/commit/5e15f0195069af983fb688d20e9019eb7393acef))
* **interface-slack:** use generic reply/react/upload extension tool names and hide slack-post during threaded turns ([b43164b](https://github.com/cedricziel/assistant/commit/b43164b60b722066a5b6434ea1e6bf41d1631b58))
* **llm:** handle empty content from thinking models (qwen3) ([46be85a](https://github.com/cedricziel/assistant/commit/46be85ab25e78e8d3a9fc82ccbe7251ae095e06e))
* **runtime:** record end_turn tool result ([5d10217](https://github.com/cedricziel/assistant/commit/5d10217f3ef55c4eb8b582895f4c79e075f8eb61))
* **signal:** add missing trace_cx parameter to run_turn_streaming ([e668253](https://github.com/cedricziel/assistant/commit/e6682538b6863bb56ac230b2fab4ff5cc05e52a1))

## [0.1.5](https://github.com/cedricziel/assistant/compare/v0.1.4...v0.1.5) (2026-02-23)


### Features

* **ci:** publish APT/YUM package repo to GitHub Pages ([#34](https://github.com/cedricziel/assistant/issues/34)) ([b166763](https://github.com/cedricziel/assistant/commit/b16676325d6374bcd0479e24a7bea83d5349986d))

## [0.1.4](https://github.com/cedricziel/assistant/compare/v0.1.3...v0.1.4) (2026-02-23)


### Features

* **cli:** unified binary with ambient skill plugin architecture ([#32](https://github.com/cedricziel/assistant/issues/32)) ([90364f2](https://github.com/cedricziel/assistant/commit/90364f25a4cddf0bb11aff1440f0c1326cbaa890))
* **packaging:** systemd user services for Slack and Mattermost bots ([90364f2](https://github.com/cedricziel/assistant/commit/90364f25a4cddf0bb11aff1440f0c1326cbaa890))

## [0.1.3](https://github.com/cedricziel/assistant/compare/v0.1.2...v0.1.3) (2026-02-23)


### Features

* **memory:** memory-get + memory-search with FTS5/vector indexing; remove SafetyGate ([#27](https://github.com/cedricziel/assistant/issues/27)) ([9ddbace](https://github.com/cedricziel/assistant/commit/9ddbaceb2ed8207693dcfbb2175741513eb31129))

## [0.1.2](https://github.com/cedricziel/assistant/compare/v0.1.1...v0.1.2) (2026-02-22)


### Features

* add bash skill ([90d5330](https://github.com/cedricziel/assistant/commit/90d53306e11aae8f888cf3ea4dc80d9d54c9c889))
* **cli:** add reset subcommand to wipe all assistant data ([5670653](https://github.com/cedricziel/assistant/commit/5670653cdcd39674160fac092b973f59454b28f0))
* **core:** add LlmProviderKind to LlmConfig for future provider selection ([ed7abcb](https://github.com/cedricziel/assistant/commit/ed7abcb6e70b5e779a898f5693bf417b749961b9))
* **core:** embed bundled skills into the binary at compile time ([ae0969e](https://github.com/cedricziel/assistant/commit/ae0969e76e4dd081bc738da8518c4e383d3d182f))
* **core:** improve default memory file templates ([6c0c959](https://github.com/cedricziel/assistant/commit/6c0c959c24b919360fbebfd1d6990cc330f7f6dc))
* **core:** instruct LLM when and how to write daily notes ([e8f6cd1](https://github.com/cedricziel/assistant/commit/e8f6cd1ddc9b3ed85e805b560846d03fc9a1458a))
* **interface-slack:** presence and typing status indicators ([3b6ecf5](https://github.com/cedricziel/assistant/commit/3b6ecf5dfdf2cd49eb8b8ad20e5789da16026781))
* **llm:** add LlmProvider trait with Capabilities and ToolSupport ([920d3d3](https://github.com/cedricziel/assistant/commit/920d3d3efcff01f309add3b6f3007a7cd85172e6))
* **llm:** ChatHistoryMessage enum with structured tool-call variants ([96f17d7](https://github.com/cedricziel/assistant/commit/96f17d7c8812075ccaf07a105606dc28d5251ff3))
* **llm:** support multiple simultaneous tool calls ([7ec9d0d](https://github.com/cedricziel/assistant/commit/7ec9d0d43fff6b1f82d2792d01c8b1db88c0f53b))
* **provider-ollama:** new crate with OllamaProvider implementing LlmProvider ([ce6911d](https://github.com/cedricziel/assistant/commit/ce6911d9795d9884ce712163b32ed65461cf22b4))
* **runtime:** add end_turn tool and soften messaging-interface prompt ([8a9f832](https://github.com/cedricziel/assistant/commit/8a9f832f6c60798c1619e75e763ee8c01aa2cbb4))
* **scheduler:** wire scheduler and add heartbeat loop ([2043ee4](https://github.com/cedricziel/assistant/commit/2043ee43386fa4c2a15c3064016ffbfc303cc5d5))
* **skills-executor:** add file-read, file-write, file-edit, file-glob, web-search builtins ([a577eec](https://github.com/cedricziel/assistant/commit/a577eecd2514d76dd57ab8f761abed49dcd72f11))
* **skills-executor:** add memory-patch builtin skill ([1889fe3](https://github.com/cedricziel/assistant/commit/1889fe3f55e94ebf8368d6a7c4eb4ecbe4bc9e45))
* **storage:** persist tool-call and tool-result messages to DB ([e449b24](https://github.com/cedricziel/assistant/commit/e449b2459a832f7c3875668f2e8e2928db67acc2))
* **tools:** JSON Schema param validation and output_schema for ToolHandler ([25345f5](https://github.com/cedricziel/assistant/commit/25345f5319a5144835214cefffbd141772581b20))
* **tools:** proper JSON Schema for all ToolHandler param schemas ([7b383ec](https://github.com/cedricziel/assistant/commit/7b383ec8c0bac302d7ec9b037938ea8a1610e261))
* **tools:** wire output_schema and structured data into observations ([bf02232](https://github.com/cedricziel/assistant/commit/bf02232c2845f8b6c0e0c1c767f04f642ab21168))


### Bug Fixes

* **interface-slack,runtime:** prevent double replies and concurrent turns ([94d6bac](https://github.com/cedricziel/assistant/commit/94d6bac48b5ff35b673f478651a6baac4322fabc))
* **interface-slack:** convert Markdown to Slack mrkdwn before posting ([6e5767c](https://github.com/cedricziel/assistant/commit/6e5767c6c45ecc8c88602d36d8907bbef54c84bf))
* **runtime:** persist tool results for all early-exit paths in orchestrator ([5c96352](https://github.com/cedricziel/assistant/commit/5c9635251a1f9b57c083bb7ec5f4683172d2005f))
* **runtime:** prevent double-posting and wrong tool in Slack auto-post fallback ([1f4fc6b](https://github.com/cedricziel/assistant/commit/1f4fc6bb77e7bbec1b728b886631259920478071))
* **runtime:** require ack before end_turn in messaging interfaces ([9af5fbc](https://github.com/cedricziel/assistant/commit/9af5fbc1d02043312eb6d7d8321b1394c7b423c0))
* **skills:** correct memory-patch SKILL.md frontmatter format ([8cd1dee](https://github.com/cedricziel/assistant/commit/8cd1deedc3e6513c02d2fd2103a4ca5f2b481206))
* **storage:** make migration 005 idempotent with IF NOT EXISTS ([2deb103](https://github.com/cedricziel/assistant/commit/2deb1038184da2783584b87f831a3d4a2c300732))
* **storage:** revert IF NOT EXISTS — macOS system SQLite &lt; 3.37 unsupported ([5d8f730](https://github.com/cedricziel/assistant/commit/5d8f73035bc1c445b9dd41eb3e7cb2cd78b594d3))
* **storage:** track applied migrations to prevent re-running on each launch ([6d8d29b](https://github.com/cedricziel/assistant/commit/6d8d29b992573b63ad66232642fab3ea02e55d9c))
