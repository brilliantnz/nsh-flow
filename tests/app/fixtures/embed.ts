// Tells fixture entries they are embedded in the browsable shell instead of
// opened directly. The shell imports this module FIRST, before any fixture,
// so the flag is set before the fixture modules evaluate their entry mounts
// (ESM evaluates imports in order) and each entry stands down.
(globalThis as { __nshFlowFixtureEmbedded?: boolean }).__nshFlowFixtureEmbedded = true;
