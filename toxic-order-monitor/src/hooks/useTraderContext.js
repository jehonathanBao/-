import useObservedResource from "./useObservedResource.js";
import {expireTraderContext,fetchTraderContext} from "../api/traderContext.js";
export default function useTraderContext(){
  const {data,failed,now}=useObservedResource(fetchTraderContext);
  return {snapshot:data?expireTraderContext(data,now,failed):null,failed,now};
}
