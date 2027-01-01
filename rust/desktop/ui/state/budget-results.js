// Compare the same stable material ID, using exact hundredths from the
// native expectation DTO. Never combine different material units.
export function budgetLuck(actual,expected){
 if(typeof actual!=='string'||typeof expected!=='string'||!/^\d+$/.test(actual)||!/^\d+(?:\.\d{1,2})?$/.test(expected))return null;
 const [whole,fraction='']=expected.split('.');
 const a=BigInt(actual)*100n,e=BigInt(whole)*100n+BigInt(fraction.padEnd(2,'0'));
 return compareLuck(a,e,false);
}
export const luckIcons={unlucky:'🌚',lucky:'👍',neutral:'😳'};

// Evaluate the observed success rate, not the total visits to that stage.
// Downstream resets/retreats increase visits and successes together; they
// must not make a successful earlier stage look unlucky.
export function budgetActionLuck({attempts,successes,weight,range}){
 if(typeof attempts!=='string'||typeof successes!=='string'||!/^\d+$/.test(attempts)||!/^\d+$/.test(successes)||!Number.isSafeInteger(weight)||!Number.isSafeInteger(range)||weight<=0||weight>=range)return null;
 const a=BigInt(attempts),s=BigInt(successes);
 if(a===0n||s>a)return null;
 return compareLuck(s*BigInt(range),a*BigInt(weight),true);
}
function compareLuck(actual,expected,higherIsBetter){
 if(actual*100n>expected*102n)return higherIsBetter?'lucky':'unlucky';
 if(actual*100n<expected*98n)return higherIsBetter?'unlucky':'lucky';
 return 'neutral';
}
