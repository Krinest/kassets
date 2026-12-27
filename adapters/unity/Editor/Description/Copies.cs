// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;

namespace Kassets
{
    public sealed class Copies
    {
        public Copies(string folder, Func<string, string> onDisk = null) { }
        public void Before(string path) { }
        public List<string> PutBack(Action<string> delete) => throw new Exception("not written yet");
        public IEnumerable<string> Written() { yield break; }
    }
}
