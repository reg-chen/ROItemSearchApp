import {budgetActionLuck,luckIcons} from '../state/budget-results.js';
import {formatBudgetQuantity} from '../state/budget-prices.js';

// Both tools use the exact Core-projected per-action probability. Keep the
// same visual treatment and tooltip for enchant, resets, refine and grading.
export function budgetSuccessCell({element:el,t,action,simulation}){
 const luck=simulation?budgetActionLuck(action):null;
 const rate=Number.isSafeInteger(action.weight)&&Number.isSafeInteger(action.range)&&action.range>0?
  t('q.budgetExpectedRate',{rate:(100*action.weight/action.range).toLocaleString('en-US',{maximumFractionDigits:6})}):'';
 const label=luck?[t('q.budgetLuck.'+luck),rate].filter(Boolean).join(' · '):rate;
 return el('td',{},[el('span',{text:formatBudgetQuantity(action.successes),title:rate}),...(luck?[el('span',{class:'enchant-budget-luck budget-action-luck',text:luckIcons[luck],title:label,'aria-label':label,role:'img'})]:[])]);
}
