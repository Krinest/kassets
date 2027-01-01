// SPDX-License-Identifier: MIT
using System;

// The names of Unity that the types of the pieces are written with, and nothing of what they do: enough to compile those types,
// and the samples that need nothing else.
namespace UnityEngine
{
    public class ScriptableObject { }

    public class MonoBehaviour { }

    public class Material { }

    public struct Vector2 { }

    // Its numbers, which the sample "Free a part" reads.
    public struct Vector3
    {
        public float x, y, z;

        public Vector3(float x, float y, float z)
        {
            this.x = x;
            this.y = y;
            this.z = z;
        }
    }

    public struct Quaternion { }

    public sealed class PreferBinarySerialization : Attribute { }

    public sealed class DisallowMultipleComponent : Attribute { }
}
