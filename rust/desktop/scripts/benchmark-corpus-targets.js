// Recreate exactly the normal editor's verified monster snapshot settings
// for generated benchmark projects. No duplicate target-field mapping.
import readline from 'node:readline';
import {applyMonsterSnapshot} from '../ui/state/damage-inputs.js';

for await (const line of readline.createInterface({input:process.stdin,crlfDelay:Infinity})) {
  const row=JSON.parse(line);
  const draft={targetId:null,combatSettings:row.project._roitemsearch_combat};
  applyMonsterSnapshot(draft,String(row.target),row.monster);
  row.project._roitemsearch_combat=draft.combatSettings;
  row.project.target=Number(draft.targetId);
  delete row.monster;
  process.stdout.write(JSON.stringify(row)+'\n');
}
