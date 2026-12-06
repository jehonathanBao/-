// Parent tests do not install the separate Vela build's Pine runtime.
// Native lifecycle tests must keep it lazy; accidental activation fails loudly.
export class PineEngine {
  constructor() { throw new Error("Pine runtime must remain lazy in parent lifecycle tests"); }
}
