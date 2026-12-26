/** WCAG AA (4.5) on a sheet, the lightest thing text sits on, measured against the background. */
const LEAST_CONTRAST = 5.2;
const BACKGROUND_LUMINANCE = 0.003;

const known = new Map<string, string>();

/**
 * A state's own colour, lightened until it reads as text. Board colours are
 * chosen for dots and tabs; several are too dark for 12 px numbers.
 */
export function readableColor(color: string): string {
  const cached = known.get(color);
  if (cached) return cached;
  const match = /^#([0-9a-f]{6})$/i.exec(color.trim());
  let result = "#9aa5b8";
  if (match) {
    let channels = [0, 2, 4].map((at) => parseInt(match[1].slice(at, at + 2), 16));
    while (contrast(channels) < LEAST_CONTRAST) {
      channels = channels.map((channel) => Math.min(255, Math.ceil(channel + (255 - channel) * 0.08)));
    }
    result = `#${channels.map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
  }
  known.set(color, result);
  return result;
}

function contrast(channels: readonly number[]): number {
  const [red, green, blue] = channels.map((channel) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return (0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05) / (BACKGROUND_LUMINANCE + 0.05);
}
