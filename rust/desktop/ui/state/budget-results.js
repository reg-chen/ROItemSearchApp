// Compare the same stable material ID, using exact hundredths from the
// native expectation DTO. Never combine different material units.
export function budgetLuck(actual,expected){
 if(!/^\d+$/.test(actual)||!/^\d+(?:\.\d{1,2})?$/.test(expected))return null;
 const [whole,fraction='']=expected.split('.');
 const a=BigInt(actual)*100n,e=BigInt(whole)*100n+BigInt(fraction.padEnd(2,'0'));
 if(a*100n>e*102n)return 'unlucky';
 if(a*100n<e*98n)return 'lucky';
 return 'neutral';
}
export const luckIcons={unlucky:'🌚',lucky:'👍',neutral:'😳'};
