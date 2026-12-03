// Several union and mapped types used together with ordinary code.
const loadName = async () => {
  return {
    name: 'Hello, TypeScript!',
  };
};

type NameResult = Awaited<ReturnType<typeof loadName>>;
const nameResult: NameResult = {
  name: 'Hello, TypeScript!',
};

console.log(nameResult);

type RoleAttributes =
  | {
      role: 'admin';
      permission: 'all';
    }
  | {
      role: 'user';
    }
  | {
      role: 'manager';
    };

type AdminRole = Extract<RoleAttributes, { role: 'admin' }>;
const adminRole: AdminRole = {
  role: 'admin',
  permission: 'all',
};

console.log(adminRole);

type Settings = {
  foo: string;
  bar: number;
  zoo: boolean;
  metadata?: unknown;
};

type PartialSettings = Partial<Settings>;

const partialSettings: PartialSettings = {
  foo: 'Testing Partial Type',
  bar: 42,
  zoo: true,
};

console.log(partialSettings);

function describe(settings: Settings | PartialSettings): string {
  return String(settings.foo ?? 'none');
}

console.log(describe(partialSettings));
