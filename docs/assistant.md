# The AI assistant

For a question and suggestion that room members can see, use the [group assistant](shared-authoring.md#ask-the-group-assistant). This guide covers personal conversations.

Choose the floating sparkle button **AI assistant**. It sits at the lower right while reading and beside the toolbar while editing. Anyone signed in as a person who can propose a change can use it. A reader, a visitor and an agent cannot.

## Write and review

1. Open a page and choose its title under **Context**, or choose **Whole wiki**. Choose an enabled model. Each conversation keeps its model provider and scope. Use **+** to start a new one.
2. Ask a question, or choose **Draft a page**, **Edit this page**, **Draw a diagram** or **Organize pages**. The last choice uses the catalog of the whole wiki. Describe what to change, then press Enter. Shift+Enter adds a line.
3. Open the preview. It shows the changed lines, the diagram or each move. Check facts, links, paths and warnings. **Edit** lets you correct the draft or leave a file out. **Check and preview** checks it again. These corrections belong to the proposal. The conversation keeps the original answer.
4. **Send for review** creates a proposal in your name. The message names the draft path. A person with permission can approve or reject it in **Review**. A reply alone cannot change the wiki, even if the model describes a change in the past tense.

For **Organize pages**, the [move preview](design.md#moving-documents) includes updates to references across the wiki. Choose **Confirm and propose** to submit the moves together for review. If one response includes both moves and text drafts, use **Edit** to remove one group. Reopen the original response to review the other group separately.

The history button reopens your conversations. To remove one, choose its trash button and confirm. Deleting a conversation leaves proposals and published documents in place. A conversation holds up to 24 exchanges. The model receives the recent turns that fit the context budget.

## Manage models and credentials

On the first start the wiki creates the administrator named by `WIKI_OWNER` (default `owner`). Open the private sign-in link from the startup log and set an email and password. An ordinary restart keeps the same account and password.

Open **Administration → Features and AI** with that account. Saved choices take precedence over the environment. Each switch can follow its installation default. Save to apply the choices to new requests without restarting. Reload other open tabs to update their buttons.

1. Enable **AI assistant**. Select Ollama, OpenAI, Claude or Gemini and enter a model name available at that service. Selecting one model limits authors to that model. The installation default restores the models and keys configured in the environment. Old conversations with a disabled provider remain readable.
2. Set the output limit (256–8192 tokens) and timeout (5–300 seconds). For Ollama you can also set temperature from 0 to 1. Organizing pages always uses zero. The server chooses the service address, including `WIKI_AI_OLLAMA_URL`.
3. For cloud providers, use a key from the environment or enter a new key. A saved key applies to its provider when you select it in the panel. Leave the field blank to keep it. To rotate it, enter a replacement and save. To remove it, check **Remove the stored key when saving**. If there is no environment key, disable chat in the same save or supply a replacement before enabling chat again.

### Installation master key

To save cloud credentials from the browser, generate a random 32-byte key once using `openssl rand -base64 32`. Set the result as `WIKI_AI_MASTER_KEY` in the server's secret configuration and restart it. Use HTTPS for remote administration. Keep a separate, protected backup of the key and use the same value on all replicas. Do not commit it or put it in a database backup.

The server encrypts provider keys with AES-256-GCM and a fresh random nonce, binding each credential to the provider name. The panel only receives its status. A missing or incorrect master key leaves saved credentials locked. Restore the original master key or enter replacement credentials. To change the master key, reprovision the saved provider credentials under the new key. Changing an API key does not require changing the master key.

The local example launcher creates `data/assistant/example-master.key` with owner-only permissions when no installation key is supplied. Keep this file across restarts.

## Enable or disable chat

When the switch follows the installation default, set `WIKI_CHAT_ENABLED=1` on the wiki server and restart it. With Docker Compose, recreate the wiki container after editing `.env`. Reload any open tabs. With chat enabled and no configured model, authors can read history and see setup instructions. Sending a message needs a model.

Set `WIKI_CHAT_ENABLED=0` to hide the button and disable messages and conversation history at `/api/assistant`, even with provider keys present. Stored conversations remain available when chat is enabled again. Leaving the switch blank enables chat only when at least one model is configured.

The [MCP server](agents.md) is independent. For chat alone, set `WIKI_CHAT_ENABLED=1` and `WIKI_MCP_ENABLED=0`.

## Configure a model

The wiki server makes the requests. Set the variables in its environment and restart it. The container settings are in `deploy/.env.example`. Only configured choices appear. Keys stay on the server.

| Service | Variables |
| --- | --- |
| Ollama | `WIKI_AI_OLLAMA_MODEL` and optionally `WIKI_AI_OLLAMA_URL`, which defaults to `http://127.0.0.1:11434` |
| OpenAI | `WIKI_AI_OPENAI_MODEL` and `WIKI_AI_OPENAI_KEY` |
| Claude | `WIKI_AI_CLAUDE_MODEL` and `WIKI_AI_CLAUDE_KEY` |
| Gemini | `WIKI_AI_GEMINI_MODEL` and `WIKI_AI_GEMINI_KEY` |

For a local model, start Ollama on the same machine as the wiki, then run these commands in the repository.

```sh
ollama pull qwen3:4b-instruct
WIKI_CHAT_ENABLED=1 WIKI_AI_OLLAMA_MODEL=qwen3:4b-instruct pnpm start
```

To reopen the local example with the same owner credentials, run `tools/assistant-example.sh`. It uses an existing Ollama server on the loopback address or starts one, checks for the model and downloads it if necessary. It looks for the executable under `data/assistant/runtime` or on the command path. The default model is about 2.5 GB. Set `WIKI_AI_OLLAMA_MODEL` to use another local model.

Inside a container the loopback address belongs to the container. Use the address of a trusted Ollama service reachable by the server. For cloud services, use a model available to the installation. The adapters use [Ollama chat](https://docs.ollama.com/api/chat), [OpenAI Chat Completions](https://platform.openai.com/docs/api-reference/chat/create), [Claude Messages](https://platform.claude.com/docs/en/api/messages/create) and [Gemini's OpenAI-compatible endpoint](https://ai.google.dev/gemini-api/docs/openai). Cloud requests may incur charges.

## What the model receives

The server sends the prompt, recent conversation context and the selected material to the chosen service. A page question uses the saved revision. Unsaved text, comments and attachments are excluded. Whole-wiki mode searches the documents the person can read. It supplies a bounded catalog of up to 100 titles and paths and text from up to six documents, with 16,000 bytes of text in total. **Organize pages** uses the catalog without document bodies. Recent turns can include earlier drafts. Use a new conversation to start without them.

The assistant drafts Markdown and Mermaid files, up to eight changes per answer. A truncated document cannot be rewritten. Folder suggestions preserve each file name and extension. The server checks the paths, source revisions, access rules and content. It refuses deletion requests from the model.

The PostgreSQL table `assistant_chats` holds prompts, answers, draft previews and source revision numbers per person. The server checks the original and current source paths again when opening or continuing a conversation. A closed source makes its conversation unavailable. The list still lets its owner delete it. The model provider may have its own retention policy.
