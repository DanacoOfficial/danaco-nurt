class Animal {
    [string]$Name
    Animal([string]$name) { $this.Name = $name }
    [string] Speak() { return '...' }
    [string] Describe() { return "$($this.Name) says $($this.Speak())" }
}
class Dog : Animal {
    Dog([string]$name) : base($name) { }
    [string] Speak() { return 'woof' }
}
[Dog]::new('Rex').Describe()
[Animal]::new('Generic').Describe()
([Dog]::new('Rex') -is [Animal])
