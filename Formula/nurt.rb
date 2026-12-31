# Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/homebrew/nurt.rb.in
# Responsibility:   Template of the Homebrew formula of Danaco Nurt in the tap.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.16, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

class Nurt < Formula
  desc "Command shell and language where every change can be undone"
  homepage "https://nurt.danaco-group.pl"
  version "0.1.16"
  license :cannot_represent

  depends_on "dotnet"

  on_macos do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.16/nurt-0.1.16-aarch64-apple-darwin.tar.gz"
      sha256 "33a428be9222bced25d782bca67d92375523dcf48cc7d40e30a14e3c955faf11"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.16/nurt-0.1.16-x86_64-apple-darwin.tar.gz"
      sha256 "7c27694e171ef3aea852543bbb6b7199808ad0d4f4fc94dff0dd07445c283b57"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.16/nurt-0.1.16-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "ae73bf1e28e60b8086a10ac2e7d9b39bcd565a2c58e8e665ffccf35ee2e9eaa7"
    end
    on_intel do
      url "https://github.com/DanacoOfficial/danaco-nurt/releases/download/v0.1.16/nurt-0.1.16-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "92217b30641ad172672f529e2f24b9889e6534950d2db819e3228ddf8467071a"
    end
  end

  def install
    bin.install "nurt"
    # The names of the compatibility interpreters stay in a private directory,
    # so that the formulae node, powershell and bash do not conflict with this
    # one; the caveats name the directory to put at the end of PATH.
    (libexec/"compat").mkpath
    %w[sh bash pwsh powershell node npm npx].each do |name|
      (libexec/"compat").install_symlink bin/"nurt" => name
    end
    odie "the archive lacks the OpenSSL component" unless (buildpath/"openssl").directory?
    (lib/"nurt/openssl").install Dir["openssl/*"]
    man1.install Dir["man/man1/*"] if (buildpath/"man/man1").directory?
    bash_completion.install "completions/nurt.bash" => "nurt" if (buildpath/"completions/nurt.bash").exist?
    zsh_completion.install "completions/_nurt" if (buildpath/"completions/_nurt").exist?
    fish_completion.install "completions/nurt.fish" if (buildpath/"completions/nurt.fish").exist?
  end

  def caveats
    <<~EOS
      nurt runs as sh, bash, pwsh, powershell, node, npm and npx under the names in
        #{opt_libexec}/compat
      Add that directory at the end of PATH to use them; programs of the same
      name that are found earlier keep precedence, and after they are removed
      the names reach nurt:
        export PATH="$PATH:#{opt_libexec}/compat"
      Removing the formula removes the names.
    EOS
  end

  test do
    assert_match(/\Anurt \d/, shell_output("#{bin}/nurt version"))
    %w[sh bash pwsh powershell node npm npx].each do |name|
      assert_equal bin/"nurt", (libexec/"compat"/name).readlink
    end
  end
end

# Copyright (c) 2026 Dariusz Naharnowicz | Danaco. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
