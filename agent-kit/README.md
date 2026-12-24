# The kit for agents of lonely-wiki

The kit lets an agent read, write and keep a lonely-wiki. It holds the address of the wiki's server of the Model Context Protocol and four skills that say how to use its tools well.

| Skill | The agent uses it when the person asks |
|---|---|
| `answer-from-the-wiki` | What the wiki says about something, with the path of each document |
| `write-in-the-wiki` | To write or change pages and diagrams, as one change that a person reviews |
| `keep-the-wiki-true` | To find what is broken, unanswered or out of date, and propose the repairs |
| `publish-a-story` | To put a story of lonely-chart in the wiki and show it inside a page |

## What you need

*   A lonely-wiki that you can reach, and its address.
*   An access for the agent. The owner makes it in **Access**, with the kind **An agent** and the role **reader** or **proposer**. The wiki shows the token once.

## Use it in Claude Code

1.  Give the address and the token to the environment, not to a file:

    ```console
    $ export LONELY_WIKI_URL=https://wiki.example.com
    $ export LONELY_WIKI_TOKEN=<the token that Access showed>
    ```

    Without `LONELY_WIKI_URL` the kit asks the wiki of this computer, `http://127.0.0.1:4780`.

2.  Start Claude Code with the kit:

    ```console
    $ claude --plugin-dir agent-kit
    ```

3.  Ask. "What does the wiki say about settlement?" uses `answer-from-the-wiki`. "Document how a refund works" uses `write-in-the-wiki`, and the change waits in **Review**.

`claude plugin validate agent-kit` checks the kit before you use it.

## Use only the tools

The skills are optional. Any client that speaks the Model Context Protocol over HTTP reaches the tools at `/mcp` of the wiki, with the token in the header `Authorization: Bearer <token>`. In Claude Code, without the kit:

```console
$ claude mcp add --transport http lonely-wiki https://wiki.example.com/mcp --header "Authorization: Bearer <token>"
```

**Access** shows this line with the token when it makes the access of an agent.

## Privacy

The kit talks to one server: the wiki whose address you gave it. It sends nothing anywhere else, and it holds no token. The wiki keeps the last calls of each agent, which the owner sees in **Access**: the agent, the tool, the start of what it asked, and whether it was refused.

## What the agent may do

The wiki decides, not the kit. An agent reads what a person with its access reads, proposes changes that a person approves, and publishes alone only in the folders that the owner named for it. No agent approves a change. The tools and the rules are in [the layer for agents](../docs/agents.md).

The kit is under the MIT license, as the wiki is.
