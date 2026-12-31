// SPDX-License-Identifier: MIT
using UnityEngine;

namespace Kassets.Tests
{
    // An asset of the project that refers to an object, as a ScriptableObject of a game does.
    public sealed class Holder : ScriptableObject
    {
        public Object target;
        public Object[] others;
        public string data;
    }
}
