# Several chats on one ticket

All task chat tabs currently display the same label. The list hides ended chats as soon as another chat is live, and after the last chat ends it retains just one. Stories already rolls up run counts, but the status glyphs do not identify the specific chat waiting for input. Keep the current tab order, lifecycle badges and keyboard behavior, and identify the runs using the same names in the strip and the Stories row.

| State | Ticket tabs | Stories row | Start and End |
| --- | --- | --- | --- |
| One live chat | Chat with its run suffix and a Workflow mark when assigned, with its lifecycle badge | Current lifecycle indicator | Starting uses the existing stage action and host selector |
| Several live chats | One named tab per run with distinct names and current lifecycle | Live chat count | Adding a chat opens its own tab and leaves existing runs intact |
| One waiting for input | Waiting badge on its named tab | Name the chat waiting for attention alongside the count | Selecting the tab opens that chat |
| One ended among live ones | Keep its named tab with an ended badge and readable transcript | Count only live chats | End affects the selected run; Close still puts away only that tab |
| Ticket moves to a closed state | Every open chat tab displays the authoritative end state | Live chat summary clears | Existing stage launch eligibility governs available actions |

Use the existing Apollo status holding, workspace tab strip, run-host menu and End confirmation control. The new selection is the chat set and its display labels. No additional product state is needed.

## Review

The named tabs, attention text and End decision use the existing keyboard surfaces and lifecycle vocabulary. End has Keep, Escape, a busy state and Retry, and returns focus to the task chat area or its Conversations row. A completed End retains the tab. The tab still shows its lifecycle without depending on color, and the count is scoped to the ticket. The browser test uses the adapter's GraphQL boundary to exercise two chat statuses and restoration. Native hosted chat placement and focus still require the desktop pass.
