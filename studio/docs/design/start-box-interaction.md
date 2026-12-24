# Starting an agent on a ticket

Before this change the ticket’s Details held **Run item**, sometimes **Run now**, and the tab strip held **＋ Agent**. None of them said which model would run, on which account or Mac, and the only per-run choice was Terminal or Chat behind a caret. Changing the model meant opening the stage’s configuration, which changed it for everyone.

The start box replaces all three. Model and Mac are separate choices, both visible before the start. T3 Code’s composer is the model: a note, the model under it, the machine on a strip below.

| State | Feedback and next action |
| --- | --- |
| Ready | The model, account, effort, Mac and host the next run will use are on show. **Run <stage>** is the one filled button; **Just chat** is outlined. |
| Defaults still loading | The host reads “…”. Starting stays possible, since Rust resolves what is not picked. |
| Stage has no launch configuration | Only **Just chat**, filled. |
| One Mac, no shared Board | The Mac is plain text, not a menu. With two linked chat devices, **Where it runs** names each. |
| No chat host, or the browser | The host is plain text **In terminal**. |
| Picking a model | Favourites, accounts and one search over all of them. Search keeps focus; arrows move, Enter chooses, Escape returns to the button. |
| Account off or signed out | Listed dimmed; opening it says which, on which Mac, and what to do. |
| No match, no favourites, no models | A sentence, with the way on where there is one. |
| Picking a Mac | Each says whether it has the wanted model. One that cannot take a run is disabled with its reason. |
| The chosen Mac lacks the model | The model stays, marked **!** and in the attention colour. Starting is disabled. The note says what is missing, that nothing was switched, and offers another model or Mac. |
| The chosen Mac cannot take a run | The Mac stays. The reason, a way back and **Try again**. A Mac merely still answering reads quietly, without the warning. |
| Chat only | A model that runs only in chat, or a run on another Mac, disables **In terminal** and says why. |
| Choosing how long it lasts | **Just this run**, **This ticket and its children**, or **Every <stage> run**, each with its consequence. |
| Starting | The main button reads **Starting…**, or **Starting on <Mac>…**. Every control is held and a live region says it once. |
| Refused | The note and picks stay. A toast gives the reason and the ways out. |
| An agent is working | One line: who, on which Mac, and **Open chat** or **Open terminal**. **Start another** opens the box again. |
| It needs the person | The same line in the attention colour, saying what it waits for. |
| An agent starts while a note is being written | The box stays open under the line. |
| An automatic start cannot use its model or Mac | It waits, and the box says which of the two is the problem. |
| Ticket finished | No box. |

The per-stage choice in a stage’s configuration uses the same picker and menus, below the shared configuration, with **Same as above** and **This Mac (default)** until set.

## Review

- **Feedback:** every press changes the box at once. Starting, waiting, blocked and refused are different sentences. Attention states carry a “!” and words as well as colour.
- **Nothing is swapped silently.** What the box shows is what Rust uses; both apply the same order, and a choice that cannot run is kept and named.
- **Prevention:** the two start buttons are disabled while a choice cannot run, next to the reason and its fixes. The Run shortcut then moves focus to the control to change.
- **Keyboard:** each menu opens with Up or Down, wraps, and returns focus on Escape, Tab and choice. The app-wide keymap leaves open menus and the picker their keys. After a fix, focus lands on the main button.
- **Work is kept:** the note and picks belong to the ticket and survive changing tab or ticket, a refusal, and an agent starting by itself.
- **Reversible:** a saved choice is dropped by choosing **Just this run**, or in the stage’s configuration.
