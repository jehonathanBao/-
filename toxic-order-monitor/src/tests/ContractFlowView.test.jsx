import '@testing-library/jest-dom/vitest';
import {act,cleanup,render,screen} from '@testing-library/react';
import {afterEach,describe,expect,it,vi} from 'vitest';
import ContractFlowView from '../components/data-stream/ContractFlowView.jsx';
vi.mock('../components/data-stream/DataStreamWorkspace.jsx',()=>({default:()=> <section aria-label="三维数据流工作台"/>}));
const NOW=1_800_000_000_000;
const funding=()=>({receivedAtMs:NOW,funding:{enabled:true,symbol:'BTCUSDT',unit:'ratio_per_8h',status:'healthy',sourceAsOfMs:NOW-1000,latest:{close:.000081,observedAtMs:NOW-1000,sourceCount:2,venues:[1,2].map(()=>({status:'healthy',oiTimeMs:NOW-1000,oiNotionalUsd:1_500_000_000}))}}});
afterEach(()=>{cleanup();vi.useRealTimers();vi.unstubAllGlobals();});
describe('simple BTC market context',()=>{
 it('removes the animation and mode controls while retaining static facts',()=>{
  const socket=vi.fn(),frame=vi.fn();vi.stubGlobal('WebSocket',socket);vi.stubGlobal('requestAnimationFrame',frame);
  render(<ContractFlowView symbol="BTC" context={funding()} now={NOW}/>);
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).toHaveTextContent('+0.0081%');
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).toHaveTextContent('$3.00B');
  expect(screen.queryByRole('group',{name:'成交压力展示模式'})).not.toBeInTheDocument();
  expect(screen.queryByRole('region',{name:'三维数据流工作台'})).not.toBeInTheDocument();
  expect(screen.queryByRole('button',{name:'三维数据流'})).not.toBeInTheDocument();
  expect(screen.queryByRole('button',{name:'资金压力场'})).not.toBeInTheDocument();
  expect(socket).not.toHaveBeenCalled();expect(frame).not.toHaveBeenCalled();
 });
 it('keeps missing data absent rather than showing zero funding or OI',()=>{
  render(<ContractFlowView symbol="BTC" context={{}} now={NOW}/>);
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).toHaveTextContent('暂无有效资费与持仓快照');
  expect(screen.queryByText('$0.00B')).not.toBeInTheDocument();
 });
 it.each([c=>c.fundingFailed=true,c=>c.funding.symbol='ETHUSDT',c=>c.funding.unit='percent'])('rejects failed or mismatched funding sources',mutate=>{
  const context=funding();mutate(context);render(<ContractFlowView symbol="BTC" context={context} now={NOW}/>);
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).not.toHaveTextContent('+0.0081%');
 });
 it('expires source facts while a response remains unchanged',async()=>{
  vi.useFakeTimers();vi.setSystemTime(NOW);render(<ContractFlowView symbol="BTC" context={funding()}/>);
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).toHaveTextContent('+0.0081%');
  await act(async()=>vi.advanceTimersByTimeAsync(125000));
  expect(screen.getByRole('region',{name:'BTC 市场背景'})).toHaveTextContent('暂无有效资费与持仓快照');
 });
 it('keeps ETH in its existing pressure view without the BTC selector',()=>{
  render(<ContractFlowView symbol="ETH" now={NOW}/>);
  expect(screen.getByRole('heading',{name:'资金压力场'})).toBeInTheDocument();
  expect(screen.queryByRole('button',{name:'三维数据流'})).not.toBeInTheDocument();
 });
});
