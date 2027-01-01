// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;
using Kassets;
using UnityEngine;
using UnityEngine.SceneManagement;

// A rope that hangs from what it is tied to, sways, falls from what lets go of it, and is cut. Copy it, and change it.
//
//     var ropes = HangingRope.Hang(mast);                  // Every rope of an instance, and of what it places.
//     foreach (var rope in ropes) rope.ground = 0;
//     ropes[0].LetGo(ropes[0].ties[1]);                    // It falls from that end.
//     var rest = ropes[0].Cut(2.5f);                       // Another rope, from 2.5 m to its end.
//
// It is points along the line, each a little after the one before. What makes a rope of them is in PutRight: two points
// that are too far apart are brought nearer, and two that are too near are left alone. RopeTube.cs draws it.
//
// Hang adds it, once: do not put it on an object yourself, nor copy an instance that hangs already.
//
// What it bears, when it gives way, and what it does to what it touches, but for a flat ground, are for the game to say.
[AddComponentMenu("")]
public sealed class HangingRope : MonoBehaviour
{
    // What holds the rope at one place.
    public sealed class Tie
    {
        // That of the fixing, by which a game saves that it gave way, and the word of the script, as "shackle".
        public string id, role;
        // At how many metres of the rope as it was made.
        public float metres;
        // What it is tied to, and where, in the space of that object. A game that gives it another object, as the piece that came off
        // with this end, then calls Tighten.
        public Transform to;
        public Vector3 place;
        // Tied to what is outside of the model, as the ground: "to" is nothing, and "place" is in the world, and stays there when
        // the instance is moved. For a mast on a ship: isOutside = false, to = deck, place = deck.InverseTransformPoint(place), then
        // Tighten. For a pool: make a new instance, as a rope does not go back to its rest.
        public bool isOutside;

        // The same tie, as the other rope has it, when it is tied to a rope.
        internal Tie twin;
        // The bit of rope that has it now, and which of its points.
        internal HangingRope rope;
        internal int point;
        // Where it was at the last step.
        internal Vector3 atLastStep;

        internal bool Holds => twin == null;
        internal bool IsLost => !isOutside && to == null;
        internal Vector3 Place => isOutside ? place : to.TransformPoint(place);
    }

    // A rope and those that it is tied to, which all have the same group. One moves them all, part by part: each one by itself would
    // pull on a rope that has not moved yet.
    sealed class Group
    {
        public readonly List<HangingRope> ropes = new List<HangingRope>();
        // What there is of time for the next step.
        public double timeLeft;
        public bool sleeps;
        public int stillSteps;

        // The first that Unity still calls: a game may disable any of them.
        public HangingRope First => ropes.Find(r => r != null && r.enabled && r.gameObject.activeInHierarchy) ?? ropes[0];
    }

    // Every step is as long as the others, so that the same rope moves in the same way whatever the images: a step that
    // is longer makes another rope of it. It is taken in parts: a rope of many points stretches less so than with one part
    // whose distances are put right as many times.
    const double OneStep = 0.02;
    const int Parts = 8;
    // The most points that a long rope is made of, not counting its ties, and the least distance between two, in metres.
    const int MostPoints = 200;
    const float LeastGap = 0.001f;
    // A rope that moves by less than this at each step, for a second, sleeps. The mesh at rest is shown until a point is
    // farther than LeastShown from its place there.
    const float LeastMove = 0.0001f, LeastShown = 0.001f;
    const int StepsToSleep = 50;
    // How far its first point goes, in metres, before the places are counted from there again: the fall of a part of a step is lost in
    // the last digit of a place at 1 km.
    const float Far = 100;

    // The height of the ground, in the world, which nothing goes under. None unless the game gives it.
    public float ground = float.NegativeInfinity;
    // How much of its speed it loses in a second.
    public float drag = 0.5f;
    // The sides of the tube, read when it is first drawn, and after a cut.
    public int sides = 8;
    // In the order of their metres. To be read: LetGo takes one away.
    public readonly List<Tie> ties = new List<Tie>();

    // Of the rope as it was made, the metres where this bit starts and ends.
    public float From => metres[0];
    public float To => metres[metres.Length - 1];
    public bool Sleeps => group.sleeps;
    // Whether its tube is drawn in the place of its mesh at rest.
    public bool Moved => moved;

    RopeOfOutput asMade;
    // The points are counted from the first place of the rope: far from the middle of a world, a step would be lost in the
    // last digit of a place.
    Vector3 origin;
    // Of the object in the world: the metres are those of the script.
    float size;
    float[] metres;
    Vector3[] points;
    // Where they were, a part of a step before, which gives their speed, and at the last step, which a smooth image is drawn from.
    Vector3[] atLastPart, atLastStep;
    // The points that a tie holds, which nothing else moves.
    bool[] held;
    Group group;
    bool moved, isDrawn;
    // From which end the points are put right at this part.
    bool fromStart;
    // The tube once it is drawn, how the picture lies on it, and where its points are at this image, in the space of the object.
    RopeTube tube;
    RopePicture? picture;
    Vector3[] drawn;
    // Where its object was at the last step.
    Matrix4x4 objectAtLastStep;
    // Between two ties, when one of them is on a body.
    readonly List<(ConfigurableJoint Joint, Tie Far)> joints = new List<(ConfigurableJoint, Tie)>();

    // Where the rope is now, in the world, at some metres of the rope as it was made. The end of this bit for what is past it.
    public Vector3 PlaceAt(float at)
    {
        var i = 1;
        while (i < metres.Length - 1 && metres[i] < at) i++;
        return origin + Vector3.Lerp(points[i - 1], points[i], (at - metres[i - 1]) / (metres[i] - metres[i - 1]));
    }

    // Gives each rope of an instance to the physics, once, when it has its size. The points are "spacing" metres apart. What the
    // project renamed or took away is passed over, and said.
    public static List<HangingRope> Hang(GameObject root, float spacing = 0.1f)
    {
        var ropes = new Dictionary<Transform, HangingRope>();
        var passedOver = new List<string>();
        var all = root.GetComponentsInChildren<HasPieces>(true);
        foreach (var has in all)
            foreach (var rope in has.pieces.ropes)
            {
                var at = At(has, rope.path);
                if (at == null || at.lossyScale.x == 0)
                {
                    passedOver.Add(at == null ? NotThere(rope.path) : "\"" + at.name + "\" has a size of 0");
                    continue;
                }
                ropes[at] = at.gameObject.AddComponent<HangingRope>();
                ropes[at].asMade = rope;
            }
        foreach (var has in all)
            foreach (var said in has.pieces.ties)
            {
                var end = said.other.Length == 0 ? said.path : said.other[0].path;
                var (at, to) = (At(has, said.rope), At(has, end));
                if (at == null || to == null)
                {
                    passedOver.Add(NotThere(at == null ? said.rope : end));
                    continue;
                }
                // The project may have taken the ropes of what is placed off its variant.
                if (!ropes.TryGetValue(at, out var rope)) continue;
                var tie = new Tie { id = said.id, role = said.role, metres = said.along, rope = rope, isOutside = said.other.Length == 0 };
                if (tie.isOutside) tie.place = to.position;
                else
                {
                    tie.to = to;
                    tie.place = said.other[0].position;
                    if (ropes.TryGetValue(tie.to, out var other)) tie.twin = other.ties.Find(t => t.id == tie.id && t.to == rope.transform);
                    if (tie.twin != null) tie.twin.twin = tie;
                }
                rope.ties.Add(tie);
            }
        foreach (var rope in ropes.Values) rope.Begin(spacing);
        // Once they all have their points.
        foreach (var rope in ropes.Values) rope.Tighten();
        if (passedOver.Count > 0) Debug.LogWarning("HangingRope passes over what it cannot hang in " + root.name + ": " + string.Join(", ", passedOver.Distinct()), root);
        return ropes.Values.ToList();
    }

    static string NotThere(string path) => "\"" + path + "\" is not there";

    static Transform At(HasPieces has, string path) => path.Length == 0 ? has.transform : has.transform.Find(path);

    // The points, on the line at rest: one at each tie, and as many as it takes between two.
    void Begin(float spacing)
    {
        size = Mathf.Abs(transform.lossyScale.x);
        origin = transform.TransformPoint(asMade.line[0]);
        var length = asMade.metres[asMade.metres.Length - 1];
        spacing = Mathf.Max(spacing, length / MostPoints);
        var all = new List<float> { 0 };
        foreach (var stop in ties.Select(t => t.metres).Append(length).OrderBy(m => m))
        {
            var start = all[all.Count - 1];
            if (stop - start < LeastGap) continue;
            var steps = Mathf.Max(1, Mathf.CeilToInt((stop - start) / spacing - 0.001f));
            for (var i = 1; i <= steps; i++) all.Add(i == steps ? stop : start + (stop - start) * i / steps);
        }
        var places = all.Select(m => transform.TransformPoint(AtRest(m)) - origin).ToArray();
        Set(all.ToArray(), places, (Vector3[])places.Clone());
    }

    // The place at some metres of the line at rest, in the space of the object.
    Vector3 AtRest(float at)
    {
        var i = 1;
        while (i < asMade.metres.Length - 1 && asMade.metres[i] < at) i++;
        return Vector3.Lerp(asMade.line[i - 1], asMade.line[i], (at - asMade.metres[i - 1]) / (asMade.metres[i] - asMade.metres[i - 1]));
    }

    void Set(float[] metres, Vector3[] points, Vector3[] atLastPart)
    {
        (this.metres, this.points, this.atLastPart) = (metres, points, atLastPart);
        atLastStep = (Vector3[])points.Clone();
        held = new bool[points.Length];
        drawn = new Vector3[points.Length];
        isDrawn = false;
        if (tube == null) return;
        picture = tube.PictureFrom(0);
        Remove(tube.mesh);
        tube = null;
    }

    // To be called once a Rigidbody is given to something that a rope is tied to, or taken from it, and after a tie has another
    // object: as when a mast begins to fall.
    //
    // A body is held by a joint of the physics, that lets it come nearer and not go farther than the rope between two ties, and
    // never by the points. They know neither its mass nor what it lies on: to bring it back as a point, by its place, takes
    // its speed away or throws it, and a heavy one would hang on a rope that stretches. A body whose rope is held by nothing but
    // another rope has no joint: it falls, and its rope stretches after it.
    public void Tighten()
    {
        RemoveJoints();
        ties.RemoveAll(t => t.IsLost);
        ties.Sort((a, b) => a.metres.CompareTo(b.metres));
        Array.Clear(held, 0, held.Length);
        Tie one = null;
        foreach (var tie in ties)
        {
            tie.rope = this;
            tie.point = 0;
            for (var i = 1; i < metres.Length; i++)
                if (Mathf.Abs(metres[i] - tie.metres) < Mathf.Abs(metres[tie.point] - tie.metres)) tie.point = i;
            tie.atLastStep = tie.Holds ? tie.Place - origin : points[tie.point];
            if (!tie.Holds) continue;
            held[tie.point] = true;
            if (one != null) Join(one, tie);
            one = tie;
        }
        // It is awake.
        group = new Group { timeLeft = group?.timeLeft ?? 0 };
        group.ropes.Add(this);
        for (var i = 0; i < group.ropes.Count; i++)
        {
            var rope = group.ropes[i];
            rope.group = group;
            foreach (var tie in rope.ties)
                if (!tie.Holds && !group.ropes.Contains(tie.twin.rope)) group.ropes.Add(tie.twin.rope);
        }
    }

    void RemoveJoints()
    {
        foreach (var (joint, _) in joints)
        {
            if (joint == null) continue;
            // A body that sleeps would stay in the air: the physics does not wake what a joint held.
            joint.GetComponent<Rigidbody>().WakeUp();
            if (joint.connectedBody != null) joint.connectedBody.WakeUp();
            Remove(joint);
        }
        joints.Clear();
    }

    void Join(Tie one, Tie two)
    {
        var (body, other) = (BodyOf(one), BodyOf(two));
        if (body == null) (one, two, body, other) = (two, one, other, null);
        if (body == null || body == other) return;
        var joint = body.gameObject.AddComponent<ConfigurableJoint>();
        joint.autoConfigureConnectedAnchor = false;
        joint.connectedBody = other;
        joint.anchor = body.transform.InverseTransformPoint(one.Place);
        // In the world when the other end is no body.
        joint.connectedAnchor = other == null ? two.Place : other.transform.InverseTransformPoint(two.Place);
        joint.xMotion = joint.yMotion = joint.zMotion = ConfigurableJointMotion.Limited;
        joint.linearLimit = new SoftJointLimit { limit = Mathf.Abs(two.metres - one.metres) * size };
        // A lamp still knocks against the post that it is tied to.
        joint.enableCollision = true;
        joints.Add((joint, two));
    }

    static Rigidbody BodyOf(Tie tie) => tie.isOutside ? null : tie.to.GetComponentInParent<Rigidbody>(true);

    public void Wake() => (group.sleeps, group.stillSteps) = (false, 0);

    // The rope falls from there, and so does the other one when it was tied to a rope.
    public void LetGo(Tie tie)
    {
        tie.rope.ties.Remove(tie);
        if (tie.twin != null && tie.twin.rope != null)
        {
            tie.twin.rope.ties.Remove(tie.twin);
            tie.twin.rope.Tighten();
        }
        tie.rope.Tighten();
    }

    // Cuts it at some metres of the rope as it was made, whatever was cut since, and gives the bit that goes from there to
    // the end, with its ties. This one keeps what is before, and a tie that is right there. None when it has not that place.
    public HangingRope Cut(float at)
    {
        if (at <= From + LeastGap || at >= To - LeastGap) return null;
        moved = true;
        Draw(1);
        var next = new GameObject(name) { layer = gameObject.layer };
        next.transform.SetParent(transform.parent, false);
        next.transform.SetLocalPositionAndRotation(transform.localPosition, transform.localRotation);
        next.transform.localScale = transform.localScale;
        // With no parent, it is in the active scene, and would outlive that of the rope.
        if (transform.parent == null) SceneManager.MoveGameObjectToScene(next, gameObject.scene);
        next.AddComponent<MeshFilter>();
        var (mine, its) = (GetComponent<MeshRenderer>(), next.AddComponent<MeshRenderer>());
        its.sharedMaterials = mine.sharedMaterials;
        (its.shadowCastingMode, its.receiveShadows, its.renderingLayerMask) = (mine.shadowCastingMode, mine.receiveShadows, mine.renderingLayerMask);
        var rest = next.AddComponent<HangingRope>();
        (rest.asMade, rest.origin, rest.size, rest.ground, rest.drag, rest.sides, rest.moved) = (asMade, origin, size, ground, drag, sides, true);

        // The points before the cut, and those after it. One that is there already is where it is cut.
        var (end, start) = (metres.Count(m => m < at - LeastGap), metres.Count(m => m <= at + LeastGap));
        Vector3 Cutting(Vector3[] all) => start > end ? all[end] : Vector3.Lerp(all[end - 1], all[end], (at - metres[end - 1]) / (metres[end] - metres[end - 1]));
        var (point, pointAtLastPart) = (Cutting(points), Cutting(atLastPart));
        rest.picture = tube.PictureFrom(end - 1);
        rest.Set(metres.Skip(start).Prepend(at).ToArray(), points.Skip(start).Prepend(point).ToArray(), atLastPart.Skip(start).Prepend(pointAtLastPart).ToArray());
        Set(metres.Take(end).Append(at).ToArray(), points.Take(end).Append(point).ToArray(), atLastPart.Take(end).Append(pointAtLastPart).ToArray());

        rest.ties.AddRange(ties.Where(t => t.metres > at + LeastGap));
        ties.RemoveAll(t => t.metres > at + LeastGap);
        foreach (var tie in rest.ties)
            if (tie.twin != null) tie.twin.to = rest.transform;
        Tighten();
        rest.Tighten();
        return rest;
    }

    void FixedUpdate() => Step(Time.fixedDeltaTime);

    // Lets some time go by, in whole steps: what is left of it is for the next call. Of ropes that are tied to each other, one
    // takes the step of all: the game calls it for each, as Unity does.
    public void Step(float seconds)
    {
        // What held it is not there any more: it falls.
        foreach (var rope in group.ropes)
            if (rope != null && rope.ties.Exists(t => t.IsLost)) rope.Tighten();
        if (group.First != this) return;
        for (group.timeLeft += seconds; group.timeLeft > OneStep - 0.0001; group.timeLeft -= OneStep)
        {
            if (group.sleeps && IsPulled()) Wake();
            if (!group.sleeps) Move();
        }
    }

    // Whether something moved one of them while they were asleep: a tie, or its own object, in whose space its tube is.
    bool IsPulled()
    {
        foreach (var rope in group.ropes)
        {
            foreach (var tie in rope.ties)
                if (tie.Holds && (tie.Place - rope.origin - tie.atLastStep).sqrMagnitude > LeastMove * LeastMove) return true;
            if (rope.transform.localToWorldMatrix != rope.objectAtLastStep) return true;
        }
        return false;
    }

    void Move()
    {
        foreach (var rope in group.ropes) rope.StartStep();
        for (var part = 1; part <= Parts; part++)
        {
            foreach (var rope in group.ropes) rope.Fall(part);
            foreach (var rope in group.ropes)
                foreach (var tie in rope.ties)
                    if (!tie.Holds) rope.Meet(tie);
        }
        var most = 0f;
        foreach (var rope in group.ropes) most = Mathf.Max(most, rope.EndStep());
        group.stillSteps = most > LeastMove * LeastMove ? 0 : group.stillSteps + 1;
        group.sleeps = group.stillSteps >= StepsToSleep;
    }

    void StartStep()
    {
        // Carried far from there, by a plane or a lift, it is counted from where it is now.
        var gone = points[0];
        if (gone.sqrMagnitude > Far * Far)
        {
            origin += gone;
            for (var i = 0; i < points.Length; i++) (points[i], atLastPart[i]) = (points[i] - gone, atLastPart[i] - gone);
            foreach (var tie in ties) tie.atLastStep -= gone;
        }
        Array.Copy(points, atLastStep, points.Length);
        foreach (var (joint, far) in joints)
        {
            // What moves by itself and is no body, as a hook that a clip moves, is not known to the physics.
            if (joint == null || joint.connectedBody != null || joint.connectedAnchor == far.Place) continue;
            joint.connectedAnchor = far.Place;
            joint.GetComponent<Rigidbody>().WakeUp();
        }
    }

    void Fall(int part)
    {
        var time = (float)OneStep / Parts;
        var pull = Physics.gravity * (time * time);
        // Its speed is how far it went in the part before.
        for (var i = 0; i < points.Length; i++)
        {
            var point = points[i];
            points[i] += (point - atLastPart[i]) * (1 - drag * time) + pull;
            atLastPart[i] = point;
        }
        foreach (var tie in ties)
            if (tie.Holds) points[tie.point] = Vector3.Lerp(tie.atLastStep, tie.Place - origin, (float)part / Parts);
        PutAllRight();
        var floor = ground + asMade.width * size / 2 - origin.y;
        for (var i = 0; i < points.Length; i++)
        {
            if (held[i] || points[i].y >= floor) continue;
            points[i].y = floor;
            // What lies on the ground does not slide.
            atLastPart[i] = points[i];
        }
    }

    // Gives how far its fastest point went, squared.
    float EndStep()
    {
        foreach (var tie in ties) tie.atLastStep = points[tie.point];
        objectAtLastStep = transform.localToWorldMatrix;
        for (var i = 0; i < points.Length && !moved; i++)
            moved = (transform.TransformPoint(AtRest(metres[i])) - origin - points[i]).sqrMagnitude > LeastShown * LeastShown;
        isDrawn = false;
        var most = 0f;
        for (var i = 0; i < points.Length; i++) most = Mathf.Max(most, (points[i] - atLastStep[i]).sqrMagnitude);
        return most;
    }

    // Once for each part. What a point tells the next one goes along the rope slowly, so those that are far apart are put
    // right too: points that are 64 apart, 32, and so on to those that follow each other, then each with the ties around it.
    // From one end, then from the other at the next time, for neither to weigh more.
    void PutAllRight()
    {
        fromStart = !fromStart;
        for (var gap = Mathf.ClosestPowerOfTwo(points.Length); gap > 0; gap /= 2)
            for (var i = 0; i < points.Length - gap; i++)
            {
                var low = fromStart ? i : points.Length - gap - 1 - i;
                PutRight(low, low + gap);
            }
        var one = -1;
        for (var two = 0; two <= points.Length; two++)
        {
            if (two < points.Length && !held[two]) continue;
            for (var i = one + 1; i < two; i++)
            {
                if (one >= 0 && two < points.Length && Straighten(one, i, two)) continue;
                if (one >= 0) PutRight(one, i);
                if (two < points.Length) PutRight(i, two);
            }
            one = two;
        }
    }

    // Two points of a rope are never farther apart than the rope between them. This is all that it does: they may be nearer.
    void PutRight(int one, int two)
    {
        var apart = points[two] - points[one];
        var most = (metres[two] - metres[one]) * size;
        var far = apart.sqrMagnitude;
        if (far <= most * most || held[one] && held[two]) return;
        far = Mathf.Sqrt(far);
        apart *= (far - most) / far;
        if (held[one]) points[two] -= apart;
        else if (held[two]) points[one] += apart;
        else
        {
            points[one] += apart / 2;
            points[two] -= apart / 2;
        }
    }

    // Between two ties, a rope that is nearly taut goes aside by very little, which PutRight alone finds slowly: it would sag by
    // some centimetres. A point is no farther aside than where the rope is straight from it to each of the two. True when it
    // is all straight, and there is nothing more to put right.
    bool Straighten(int one, int at, int two)
    {
        var way = points[two] - points[one];
        var far = way.magnitude;
        var whole = (metres[two] - metres[one]) * size;
        var to = (metres[at] - metres[one]) * size;
        if (far >= whole * 0.999999f)
        {
            // Taut, or pulled farther than it is long: the game says when it gives way.
            points[at] = points[one] + way * (to / whole);
            return true;
        }
        if (far < LeastGap) return false;
        var along = (far * far + to * to - (whole - to) * (whole - to)) / (2 * far);
        if (along <= 0 || along >= far) return false;
        var most = to * to - along * along;
        var place = points[at] - points[one];
        var on = way * (Vector3.Dot(place, way) / (far * far));
        var aside = place - on;
        if (aside.sqrMagnitude > most) points[at] = points[one] + on + aside * Mathf.Sqrt(Mathf.Max(0, most) / aside.sqrMagnitude);
        return false;
    }

    // Two ropes that are tied to each other are at one place, between where each would go.
    void Meet(Tie tie)
    {
        var other = tie.twin.rope;
        var theirs = other.points[tie.twin.point] + other.origin - origin;
        var place = held[tie.point] ? points[tie.point] : other.held[tie.twin.point] ? theirs : (points[tie.point] + theirs) / 2;
        points[tie.point] = place;
        other.points[tie.twin.point] = place + origin - other.origin;
    }

    // Drawn between the last two steps, so that it is smooth when there are more images than steps.
    void LateUpdate()
    {
        if (!isDrawn) Draw(Mathf.Clamp01((float)((Time.time - Time.fixedTime + group.timeLeft) / OneStep)));
    }

    // "share" is how far the image is from the step before the last to the last one, from 0 to 1.
    public void Draw(float share)
    {
        if (!moved) return;
        if (tube == null)
        {
            var filter = GetComponent<MeshFilter>();
            // After a cut, the picture stays as it was.
            picture ??= RopePicture.Of(asMade, filter.sharedMesh);
            tube = new RopeTube(name, asMade.width, metres, sides, picture.Value);
            // In the place of the mesh at rest, with what it wears.
            filter.sharedMesh = tube.mesh;
        }
        for (var i = 0; i < points.Length; i++) drawn[i] = Vector3.Lerp(atLastStep[i], points[i], share);
        FollowTies();
        for (var i = 0; i < drawn.Length; i++) drawn[i] = transform.InverseTransformPoint(drawn[i] + origin);
        tube.Draw(drawn);
        isDrawn = Sleeps;
    }

    // What holds the rope was moved since by the physics. The rope is drawn to where it is now, and what is between two ties
    // follows both.
    void FollowTies()
    {
        Tie one = null;
        var gone = Vector3.zero;
        for (var t = 0; t <= ties.Count; t++)
        {
            var two = t == ties.Count ? null : ties[t];
            if (two != null && (!two.Holds || two.IsLost)) continue;
            var goes = two == null ? gone : two.Place - origin - drawn[two.point];
            if (one == null) gone = goes;
            for (var i = one == null ? 0 : one.point; i < (two == null ? drawn.Length : two.point); i++)
                drawn[i] += one == null || two == null ? gone : Vector3.Lerp(gone, goes, (metres[i] - metres[one.point]) / (metres[two.point] - metres[one.point]));
            (one, gone) = (two, goes);
        }
    }

    void OnDestroy()
    {
        RemoveJoints();
        if (tube != null) Remove(tube.mesh);
    }

    // At once out of a game, where a test runs it.
    static void Remove(UnityEngine.Object unused)
    {
        if (Application.isPlaying) Destroy(unused);
        else DestroyImmediate(unused);
    }
}
