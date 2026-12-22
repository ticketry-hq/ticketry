export function toolNames(item) {
  const out = [];
  const walk = (x, ns) => {
    if (Array.isArray(x)) return x.forEach((v) => walk(v, ns));
    if (!x || typeof x !== "object") return;
    if (x.type === "namespace") return walk(x.tools, x.name);
    if (x.name && x.type) out.push(`${ns ? ns + "." : ""}${x.name}`);
  };
  walk(item.tools, null);
  return out;
}
