import { usePhoneShell } from "../../parts/phoneShellContext";
import { deviceWord } from "../../parts/device";

export function NoModules() {
  const { board, showSheet } = usePhoneShell();
  return (
    <main className="screen out" tabIndex={-1}>
      <div className="centered">
        <h1 className="name">No modules open</h1>
        {board.allModules.length ? (
          <>
            <p className="p">Agents in closed modules keep running. Open a module to see its Stories on this {deviceWord()}.</p>
            <button
              type="button"
              className="btn"
              onClick={() => showSheet({ kind: "panel", panel: { part: "shell", name: "modules" } })}
            >
              Open a module
            </button>
          </>
        ) : (
          <p className="p">Add a module in Ticketry on your Mac.</p>
        )}
      </div>
    </main>
  );
}
