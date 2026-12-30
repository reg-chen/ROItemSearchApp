import test from 'node:test';
import assert from 'node:assert/strict';
import {numericText} from '../ui/presentation/number-format.js';

test('calculation and comparison use the same exact integer and finite decimal formatting',()=>{
 for(const value of ['9007199254740993','-9007199254740993','0002','0'])assert.equal(numericText(value),BigInt(value).toLocaleString());
 for(const value of [0,-0,1.234567,-1.234567,9007199254740991])assert.equal(numericText(value),value.toLocaleString(undefined,{maximumFractionDigits:4}));
 for(const value of [null,undefined,NaN,Infinity,'1.25','1e3','text',true,1n])assert.equal(numericText(value),'—');
});
