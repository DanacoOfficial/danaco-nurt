class Counter@@(<T>)@@ @@(implements Countable, Resettable)@@ {
  @@(private)@@ count@@(: number)@@ = 0;
  @@(public)@@ label@@(?: string)@@;
  @@(readonly)@@ id = 1;

  constructor(seed@@(: number)@@) {
    this.count = seed;
  }

  get total()@@(: number)@@ {
    return this.count;
  }

  increment(by@@(: number)@@ = 1)@@(: void)@@ {
    this.count += by;
  }
}
