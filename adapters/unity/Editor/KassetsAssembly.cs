// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using UnityEngine;

namespace Kassets
{
    // What the package keeps of an assembly, in <name>_prefabs/kassets.asset beside its prefabs: the
    // objects it made, and what the project said once. Nothing of it is put on what is built.
    public sealed class KassetsAssembly : ScriptableObject
    {
        [Serializable]
        public sealed class MadeObject
        {
            public string holder;   // the piece whose prefab holds it
            public string slot;     // the part that holds it in that piece, then its step
            public GameObject target;
            public double[] position, rotation, scale;  // the last place given, in the space of Kassets
        }

        [Serializable]
        public sealed class Replacement
        {
            [Tooltip("The name of the piece, as in its file: street-c3a1e980")]
            public string piece;
            public GameObject prefab;
        }

        [Serializable]
        public sealed class MaterialName
        {
            [Tooltip("The name of the material in the script")]
            public string name;
            public Material material;
        }

        [Tooltip("Prefabs of the project, each in the place of a piece")]
        public List<Replacement> replacements = new List<Replacement>();

        [Tooltip("Materials of the project, each in the place of a material of Kassets of that name")]
        public List<MaterialName> materials = new List<MaterialName>();

        [HideInInspector]
        public List<MadeObject> made = new List<MadeObject>();
    }
}
