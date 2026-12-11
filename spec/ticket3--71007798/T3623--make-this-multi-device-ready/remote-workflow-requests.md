# Remote Workflow chat requests

A receiving Mac verifies the calling Mac and Person and accepts an exact task
Workflow chat that belongs to the receiving Mac. The request carries only
identities, the source state and its shared board field stamp, the
destination state, and the workflow revision. The receiver verifies the
shared state stamp and checks that the workflow still admits the action. It
requires the destination's Auto-start policy and ignores the receiving Mac's
remote-launch consent and the initiator's provider settings.

Ending reuses the normal chat end and confirmation. Continuing composes
the destination prompt from the receiving Mac's task and run, then uses
the existing keyed chat dispatch. The delivery key is stable for the
exact run and guarded move, including retries by another authorized
member. The dispatch journal supplies the result of a lost reply.

The receiver is an internal execution operation. There is no GraphQL,
MCP or native client route for it. The authored transition command accepts
an injected Board port. A handoff prefers an eligible Workflow run on the authoring Mac and
otherwise pins the most recently started one, breaking ties by Mac and run
identity. A replacement pins all
observed live Workflow chats and confirms each End, contacting remote owners
before ending local Workflow chats. Added chats remain active. The port acts
on T3 Workflow chats. Terminal-run handling remains with the ordinary local
launch and cleanup path.
The author releases the writer while owners act, then rechecks the move.
Confirmed actions survive a lost reply or a separately refused move. An
uncertain handoff keeps its pin. A definitive receiver response that the
pinned run ended or is not owned releases an unfulfilled pin for the next
attempt. A
completed handoff commits a succeeded Automation Attempt marked continued.
A completed replacement leaves its destination eligible for ordinary
auto-start. Desktop supplies the authenticated Board command port to GraphQL
and MCP. A caller without that port refuses the move and names the remote owner.

## Author-side continuation

GraphQL, MCP, Run Now and Stage Pipeline share the authored transition
command. Put the remote action port at that command and keep the current
admission for edge permissions, blockers and revisions. Persist the exact
admitted plan before sending effects. Release the database writer during
peer I/O. Reopen it to recheck the plan and commit the move with its receipts.

A replacement pins all live Workflow runs. A handoff prefers the authoring Mac
and then the most recent run, breaking ties by Mac and run identity. The receiving Mac needs an exclusive handoff
claim for that run at the source revision. This prevents two authoring Macs
from addressing competing destinations through the same chat.

A lost response keeps the original operation and its selected run. When the
author retries, the receiver returns the disposition already recorded. A
confirmed chat action can survive an independently refused state move, so the
UI needs to show both outcomes. A completed handoff records the Automation
Attempt as continued and makes its delivery ineligible for local retries.
Existing closed-state owner cleanup stays available while another Mac is away.
