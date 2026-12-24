import { defineConfig } from "vitest/config";

// The tests that sign in hash a password with scrypt, which is slow on purpose, and the tests
// of the stories run the compiler. On a machine that is busy with something else they pass the
// five seconds that Vitest gives a test, so a test gets twenty.
export default defineConfig({ test: { testTimeout: 20_000, hookTimeout: 20_000 } });
