// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/projects/build-model/src/matrix.ts
// Responsibility:   Integer matrix arithmetic with overloads and a class hierarchy for the model project.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

export abstract class Shape {
  public abstract area(): number;

  public describe(): string {
    return `${this.constructor.name} with area ${this.area()}`;
  }
}

export class Rectangle extends Shape {
  private readonly width: number;
  private readonly height: number;

  public constructor(width: number, height: number) {
    super();
    this.width = width;
    this.height = height;
  }

  public area(): number {
    return this.width * this.height;
  }
}

export class Square extends Rectangle {
  public constructor(side: number) {
    super(side, side);
  }
}

export class Matrix {
  public readonly rows: number;
  public readonly columns: number;
  private readonly cells: number[][];

  public constructor(rows: number, columns: number, fill: (row: number, column: number) => number = () => 0) {
    this.rows = rows;
    this.columns = columns;
    this.cells = [];
    for (let row = 0; row < rows; row++) {
      const line: number[] = [];
      for (let column = 0; column < columns; column++) {
        line.push(fill(row, column));
      }
      this.cells.push(line);
    }
  }

  public at(row: number, column: number): number {
    return this.cells[row]?.[column] ?? 0;
  }

  public multiply(other: Matrix): Matrix;
  public multiply(other: number): Matrix;
  public multiply(other: Matrix | number): Matrix {
    if (typeof other === "number") {
      return new Matrix(this.rows, this.columns, (row, column) => this.at(row, column) * other);
    }
    if (this.columns !== other.rows) {
      throw new RangeError("dimension mismatch");
    }
    return new Matrix(this.rows, other.columns, (row, column) => {
      let sum = 0;
      for (let k = 0; k < this.columns; k++) {
        sum += this.at(row, k) * other.at(k, column);
      }
      return sum;
    });
  }

  public trace(): number {
    let sum = 0;
    for (let index = 0; index < Math.min(this.rows, this.columns); index++) {
      sum += this.at(index, index);
    }
    return sum;
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
