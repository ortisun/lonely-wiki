# 5. The installation chooses the model of the search by meaning

Accepted on 2026-12-16; the owner asked for the roadmap to be finished without stopping.

The wiki comes with no model and calls none. Whoever installs it gives an address and the name of a model, and the search by meaning turns on.

**Why.** To find by meaning, a model has to read every document. With a service, that sends the whole wiki out, and only the owner of the text can accept that. The address is the one that Ollama, LM Studio, vLLM and OpenAI answer, so the same setting serves a model on the same machine, where nothing leaves.

**What else was possible.** A model inside the wiki, run by a library, would work at once. It adds hundreds of megabytes to each installation and a choice of language that does not fit everyone.

**What it costs.** The search by meaning does nothing until someone sets it up. The vectors are compared one by one in memory, with no extension of PostgreSQL, so PGlite and a server behave the same. Since 2026-12-25 the wiki has no PGlite ([decision 12](0012-the-server-is-written-in-rust.md)), and the vectors are still compared in memory. At 1,024 numbers a vector, 50,000 passages take about 200 MB of memory.
