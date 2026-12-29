# A visual tour of wiki++

Follow a card payment from a search result to a study card. These screens use the sample wiki from `pnpm example`, with two favorites and a few personal notes added for the tour. Select any screenshot to enlarge it.

## Find the acquirer

Type `ac` in the sidebar search. **Acquirer** comes first. The highlighted matches below show where other documents mention it.

[![Search results for ac show Acquirer first, with matching words highlighted.](assets/tour/search.jpg)](assets/tour/search.jpg)

## Read the page

Open **Authorization** under **concepts**. The time estimate sits above the text. In the diagram, follow the **yes** branch from **Approved?** to **Hold the amount**. Compare it with the **no** branch, which skips the hold.

[![Authorization page with a reading estimate, a process diagram and links to the issuer and clearing pages.](assets/tour/reading.jpg)](assets/tour/reading.jpg)

## Explore a relationship

Open **Shortcuts → Graph** and select the blue **Authorization** node. Its immediate neighbors stay in focus. Follow a green node to a diagram, or select **Open** to read the page again.

[![Authorization selected in the graph, with links to the issuer, clearing and related diagrams highlighted.](assets/tour/network.jpg)](assets/tour/network.jpg)

## Check a move

Choose **More actions → Move**. Try the destination `payments/Authorization.md` and choose **Preview**. The example lists seven documents whose links would change. Expand an entry to inspect the edit. The warning about **Fraud score** identifies a link that needs investigation. Choose **Cancel** to leave the sample intact.

[![Move preview from concepts to payments with a warning about Fraud score and seven documents needing link updates.](assets/tour/review.jpg)](assets/tour/review.jpg)

## Animate a handoff

In the page editor, choose **Insert chart++ example**. It inserts a Salesforce to Jira handoff at the cursor. Open the diagram to edit the story without leaving the page.

[![The motion toolbar in the wiki editor previews a rotation and offers a timing curve.](assets/tour/chart-effects.jpg)](assets/tour/chart-effects.jpg)

Open **Shapes and logos** to choose a gateway or a product mark. [Edit a chart++ story](user-guide.md#edit-a-chart-story) explains how to change an entrance, choose an exit and review a change.

[![The chart++ picker lists diagram symbols, a search box and controls to browse seven pages of stencils.](assets/tour/chart-shapes.jpg)](assets/tour/chart-shapes.jpg)

## Keep a private note

Open **My notes → New note** and write a reminder about payment retries. Set the topic to **Payments**, pin it and save. Look for the pin and the **Private** label. Changing the topic does not share a note. See [who can read it](personal-notes.md#who-can-read-a-note).

[![My notes groups five private cards by topic, with two pinned notes at the top.](assets/tour/notes.jpg)](assets/tour/notes.jpg)

## Review an idea

Open **Shortcuts → Study**. Write a note explaining that authorization reserves the amount and add the question “At what stage is the amount reserved?” Start a review, recall the answer, then choose **Reveal answer**. On a new card, **Good** brings the question back in one day.

[![Answer revealed for the authorization question, with four choices from Again in ten minutes to Easy in three days.](assets/tour/recall.jpg)](assets/tour/recall.jpg)

Continue with [linked ideas and spaced review](study.md) or [write your first page](quick-start.md#write-the-first-page).
