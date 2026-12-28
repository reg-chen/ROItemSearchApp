// Frozen Python matches the trimmed keyword against each already formatted
// display line, not its underlying effect dictionary, without recalculation.
export function filterTotalEffectLines(lines, query) {
  const keyword = query.trim();
  return keyword ? lines.filter(line => line.includes(keyword)) : lines;
}
