import { useState } from "react";

const namesIn = (text: string) =>
  [...new Set(text.split(/[\n,]/).map((name) => name.trim()).filter(Boolean))];

/** The names as the person types them, blank lines and all, while the rules keep only the names. */
export function SkillsField({
  skills,
  onChange,
}: {
  skills: readonly string[];
  onChange: (skills: readonly string[]) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const isCurrent = typed !== null && namesIn(typed).join("\n") === skills.join("\n");
  return (
    <label className="field">
      <span>Skills, one on each line</span>
      <textarea
        rows={2}
        autoCapitalize="none"
        autoCorrect="off"
        spellCheck={false}
        value={isCurrent ? typed : skills.join("\n")}
        onChange={(event) => {
          setTyped(event.target.value);
          onChange(namesIn(event.target.value));
        }}
      />
    </label>
  );
}
