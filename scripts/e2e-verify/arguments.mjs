export function parseArguments(argv) {
  const options = { features: [], concurrency: 3, model: undefined, effort: undefined, agentTimeoutMs: 45 * 60 * 1000 };
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index], value = argv[index + 1];
    if (!['--feature', '--concurrency', '--model', '--effort', '--agent-timeout'].includes(flag)) throw new Error(`Unknown option: ${flag}`);
    if (!value || value.startsWith('--')) throw new Error(`${flag} requires a value`);
    if (flag === '--feature') options.features.push(value);
    else if (flag === '--model') options.model = value;
    else if (flag === '--effort') options.effort = value;
    else {
      const number = Number(value);
      if (!Number.isFinite(number) || number <= 0 || (flag === '--concurrency' && !Number.isInteger(number))) throw new Error(`${flag} requires a positive ${flag === '--concurrency' ? 'integer' : 'number of minutes'}`);
      if (flag === '--concurrency') options.concurrency = number;
      else {
        const milliseconds = number * 60 * 1000;
        if (!Number.isFinite(milliseconds) || milliseconds > 2147483647) throw new Error('--agent-timeout exceeds the maximum supported duration (35791 minutes)');
        options.agentTimeoutMs = milliseconds;
      }
    }
  }
  options.features = [...new Set(options.features)];
  return options;
}
