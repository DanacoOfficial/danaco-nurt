function identity@@(<T>)@@(value@@(: T)@@)@@(: T)@@ {
  return value;
}

const doubled = identity@@(<number>)@@(21) * 2;
const run = async@@(<T>)@@(value@@(: T)@@) => value;

class Box@@(<T>)@@ {
  value@@(: T)@@;
  constructor(value@@(: T)@@) {
    this.value = value;
  }
}
