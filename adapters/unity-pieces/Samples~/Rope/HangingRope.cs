// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Linq;
using Kassets;
using UnityEngine;

// A rope that hangs from what it is tied to, sways, falls from what lets go of it, and is cut. Copy it, and change it.
//
//     var ropes = HangingRope.Hang(mast);                  // Every rope of an instance, and of what it places.
//     foreach (var rope in ropes) rope.ground = 0;
//     ropes[0].LetGo(ropes[0].ties[1]);                    // It falls from that end.
//     var rest = ropes[0].Cut(2.5f);                       // Another rope, from 2.5 m to its end.
//
// It is points along the line, each a little after the one before. What makes a rope of them is in PutRight: two points
// that are too far apart are brought nearer, and two that are too near are left alone.
//
// What it bears, when it gives way, and what it does to what it touches, but for a flat ground, are for the game to say.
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
        // Tied to what is outside of the model, as the ground: "to" is nothing, and "place" is in the world.
        public bool isOutside;

        // The same tie, as the other rope has it, when it is tied to a rope.
        internal Tie twin;
        // The bit of rope that has it now, and which of its points.
        internal HangingRope rope;
        internal int point;
        // Where it was at the last step.
        internal Vector3 before;

        internal bool Holds => twin == null;
        internal bool IsLost => !isOutside && to == null;
        internal Vector3 Place => isOutside ? place : to.TransformPoint(place);
    }

    // Every step is as long as the others, so that the same rope moves in the same way whatever the images: a step that
    // is longer makes another rope of it. It is taken in parts: a rope of many points stretches less so than with one part
    // whose distances are put right as many times.
    const double OneStep = 0.02;
    const int Parts = 8;
    // The most points that a long rope is made of, not counting its ties, and the least distance between two, in metres.
    const int Most = 200;
    const float Least = 0.001f;
    // A rope that moves by less than this at each step, for a second, sleeps. The mesh at rest is shown until a point is
    // farther than Seen from its place there.
    const float Still = 0.0001f, Seen = 0.001f;
    const int Quiet = 50;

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
    public bool Sleeps => together[0].sleeps;
    // Whether its tube is drawn in the place of its mesh at rest.
    public bool Moved => moved;

    RopeOfOutput made;
    // The points are counted from the first place of the rope: far from the middle of a world, a step would be lost in the
    // last digit of a place.
    Vector3 origin;
    // Of the object in the world: the metres are those of the script.
    float size;
    float[] metres;
    Vector3[] points, last, before;
    // The points that a tie holds, which nothing else moves.
    bool[] held;
    // This one and those that it is tied to, which all have the same list. The first moves them all, part by part: each one
    // by itself would pull on a rope that has not moved yet.
    List<HangingRope> together;
    double late;
    bool sleeps, moved, isDrawn, up;
    int quiet;
    // Where its object was at the last step.
    Matrix4x4 stood;
    // Between two ties, when one of them is on a body.
    readonly List<(ConfigurableJoint Joint, Tie Far)> joints = new List<(ConfigurableJoint, Tie)>();

    // Where the rope is now, in the world, at some metres of the rope as it was made. The end of this bit for what is past it.
    public Vector3 PlaceAt(float at)
    {
        var i = 1;
        while (i < metres.Length - 1 && metres[i] < at) i++;
        return origin + Vector3.Lerp(points[i - 1], points[i], (at - metres[i - 1]) / (metres[i] - metres[i - 1]));
    }

    // Gives each rope of an instance to the physics, once. The points are "spacing" metres apart.
    public static List<HangingRope> Hang(GameObject root, float spacing = 0.1f)
    {
        var ropes = new Dictionary<Transform, HangingRope>();
        var all = root.GetComponentsInChildren<HasPieces>(true);
        foreach (var has in all)
            foreach (var rope in has.pieces.ropes)
            {
                var at = At(has, rope.path);
                ropes[at] = at.gameObject.AddComponent<HangingRope>();
                ropes[at].made = rope;
            }
        foreach (var has in all)
            foreach (var said in has.pieces.ties)
            {
                // The project may have taken the ropes of what is placed off its variant.
                if (!ropes.TryGetValue(At(has, said.rope), out var rope)) continue;
                var tie = new Tie { id = said.id, role = said.role, metres = said.along, rope = rope, isOutside = said.other.Length == 0 };
                if (tie.isOutside) tie.place = At(has, said.path).position;
                else
                {
                    tie.to = At(has, said.other[0].path);
                    tie.place = said.other[0].position;
                    if (ropes.TryGetValue(tie.to, out var other)) tie.twin = other.ties.Find(t => t.id == tie.id && t.to == rope.transform);
                    if (tie.twin != null) tie.twin.twin = tie;
                }
                rope.ties.Add(tie);
            }
        foreach (var rope in ropes.Values) rope.Begin(spacing);
        // Once they all have their points.
        foreach (var rope in ropes.Values) rope.Tighten();
        return ropes.Values.ToList();
    }

    static Transform At(HasPieces has, string path) => path.Length == 0 ? has.transform : has.transform.Find(path);

    // The points, on the line at rest: one at each tie, and as many as it takes between two.
    void Begin(float spacing)
    {
        size = Mathf.Abs(transform.lossyScale.x);
        origin = transform.TransformPoint(made.line[0]);
        var length = made.metres[made.metres.Length - 1];
        spacing = Mathf.Max(spacing, length / Most);
        var all = new List<float> { 0 };
        foreach (var stop in ties.Select(t => t.metres).Append(length).OrderBy(m => m))
        {
            var start = all[all.Count - 1];
            if (stop - start < Least) continue;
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
        while (i < made.metres.Length - 1 && made.metres[i] < at) i++;
        return Vector3.Lerp(made.line[i - 1], made.line[i], (at - made.metres[i - 1]) / (made.metres[i] - made.metres[i - 1]));
    }

    void Set(float[] metres, Vector3[] points, Vector3[] last)
    {
        (this.metres, this.points, this.last) = (metres, points, last);
        before = (Vector3[])points.Clone();
        held = new bool[points.Length];
        if (tube != null) Take(tube);
        (tube, isDrawn) = (null, false);
    }

    // To be called once a Rigidbody is given to something that a rope is tied to, or taken from it, and after a tie has another
    // object: as when a mast begins to fall.
    //
    // A body is held by a joint of the physics, that lets it come nearer and not go farther than the rope between two ties, and
    // never by the points. They know neither its mass nor what it lies on: to bring it back as a point, by its place, takes
    // its speed away or throws it, and a heavy one would hang on a rope that stretches.
    public void Tighten()
    {
        foreach (var (joint, _) in joints)
            if (joint != null) Take(joint);
        joints.Clear();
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
            tie.before = tie.Holds ? tie.Place - origin : points[tie.point];
            if (!tie.Holds) continue;
            held[tie.point] = true;
            if (one != null) Join(one, tie);
            one = tie;
        }
        together = new List<HangingRope> { this };
        for (var i = 0; i < together.Count; i++)
        {
            together[i].together = together;
            foreach (var tie in together[i].ties)
                if (!tie.Holds && !together.Contains(tie.twin.rope)) together.Add(tie.twin.rope);
        }
        Wake();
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

    public void Wake() => (together[0].sleeps, together[0].quiet) = (false, 0);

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
        if (at <= From + Least || at >= To - Least) return null;
        moved = true;
        Draw(1);
        var next = new GameObject(name) { layer = gameObject.layer };
        next.transform.SetParent(transform.parent, false);
        next.transform.SetLocalPositionAndRotation(transform.localPosition, transform.localRotation);
        next.transform.localScale = transform.localScale;
        next.AddComponent<MeshFilter>();
        next.AddComponent<MeshRenderer>().sharedMaterials = GetComponent<MeshRenderer>().sharedMaterials;
        var rest = next.AddComponent<HangingRope>();
        (rest.made, rest.origin, rest.size, rest.ground, rest.drag, rest.sides, rest.moved) = (made, origin, size, ground, drag, sides, true);

        // The points before the cut, and those after it. One that is there already is where it is cut.
        var (end, start) = (metres.Count(m => m < at - Least), metres.Count(m => m <= at + Least));
        Vector3 Cutting(Vector3[] all) => start > end ? all[end] : Vector3.Lerp(all[end - 1], all[end], (at - metres[end - 1]) / (metres[end] - metres[end - 1]));
        var (point, was) = (Cutting(points), Cutting(last));
        (rest.first, rest.turn, rest.metre, rest.side) = (first, turn, metre, across[end - 1]);
        rest.Set(metres.Skip(start).Prepend(at).ToArray(), points.Skip(start).Prepend(point).ToArray(), last.Skip(start).Prepend(was).ToArray());
        Set(metres.Take(end).Append(at).ToArray(), points.Take(end).Append(point).ToArray(), last.Take(end).Append(was).ToArray());

        rest.ties.AddRange(ties.Where(t => t.metres > at + Least));
        ties.RemoveAll(t => t.metres > at + Least);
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
        foreach (var rope in together)
            if (rope != null && rope.ties.Exists(t => t.IsLost)) rope.Tighten();
        if (together[0] != this) return;
        for (late += seconds; late > OneStep - 0.0001; late -= OneStep)
        {
            if (sleeps && IsPulled()) Wake();
            if (!sleeps) Move();
        }
    }

    // Whether something moved one of them while they were asleep: a tie, or its own object, in whose space its tube is.
    bool IsPulled()
    {
        foreach (var rope in together)
        {
            foreach (var tie in rope.ties)
                if (tie.Holds && (tie.Place - rope.origin - tie.before).sqrMagnitude > Still * Still) return true;
            if (rope.transform.localToWorldMatrix != rope.stood) return true;
        }
        return false;
    }

    void Move()
    {
        foreach (var rope in together) rope.StartStep();
        for (var part = 1; part <= Parts; part++)
        {
            foreach (var rope in together) rope.Fall(part);
            foreach (var rope in together)
                foreach (var tie in rope.ties)
                    if (!tie.Holds) rope.Meet(tie);
        }
        var most = 0f;
        foreach (var rope in together) most = Mathf.Max(most, rope.EndStep());
        quiet = most > Still * Still ? 0 : quiet + 1;
        sleeps = quiet >= Quiet;
    }

    void StartStep()
    {
        Array.Copy(points, before, points.Length);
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
            points[i] += (point - last[i]) * (1 - drag * time) + pull;
            last[i] = point;
        }
        foreach (var tie in ties)
            if (tie.Holds) points[tie.point] = Vector3.Lerp(tie.before, tie.Place - origin, (float)part / Parts);
        PutAllRight();
        var floor = ground + made.width * size / 2 - origin.y;
        for (var i = 0; i < points.Length; i++)
        {
            if (held[i] || points[i].y >= floor) continue;
            points[i].y = floor;
            // What lies on the ground does not slide.
            last[i] = points[i];
        }
    }

    // Gives how far its fastest point went, squared.
    float EndStep()
    {
        foreach (var tie in ties) tie.before = points[tie.point];
        stood = transform.localToWorldMatrix;
        for (var i = 0; i < points.Length && !moved; i++)
            moved = (transform.TransformPoint(AtRest(metres[i])) - origin - points[i]).sqrMagnitude > Seen * Seen;
        isDrawn = false;
        var most = 0f;
        for (var i = 0; i < points.Length; i++) most = Mathf.Max(most, (points[i] - before[i]).sqrMagnitude);
        return most;
    }

    // Once for each part. What a point tells the next one goes along the rope slowly, so those that are far apart are put
    // right too: points that are 64 apart, 32, and so on to those that follow each other, then each with the ties around it.
    // From one end, then from the other at the next time, for neither to weigh more.
    void PutAllRight()
    {
        up = !up;
        for (var gap = Mathf.ClosestPowerOfTwo(points.Length); gap > 0; gap /= 2)
            for (var i = 0; i < points.Length - gap; i++)
            {
                var low = up ? i : points.Length - gap - 1 - i;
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
        if (far < Least) return false;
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

    // Its tube, in the space of its object.
    Mesh tube;
    Vector3[] shown, across, corners, normals;
    Vector4[] tangents;
    Vector2[] round;
    // Where the picture starts on the first ring, on which side of it, and how far it goes for a whole turn and for a metre.
    Vector2 first, turn, metre;
    Vector3 side;

    // Drawn between the last two steps, so that it is smooth when there are more images than steps.
    void LateUpdate()
    {
        if (!isDrawn) Draw(Mathf.Clamp01((float)((Time.time - Time.fixedTime + together[0].late) / OneStep)));
    }

    // "share" is how far the image is from the step before the last to the last one, from 0 to 1.
    public void Draw(float share)
    {
        if (!moved) return;
        if (tube == null) MakeTube();
        for (var i = 0; i < points.Length; i++) shown[i] = Vector3.Lerp(before[i], points[i], share);
        FollowTies();
        for (var i = 0; i < shown.Length; i++) shown[i] = transform.InverseTransformPoint(shown[i] + origin);

        var way = Vector3.zero;
        for (var i = 0; i < shown.Length; i++)
        {
            // The mean way of the two bits around the point. A rope that is folded flat has none: that of the one before.
            var into = i == 0 ? Vector3.zero : (shown[i] - shown[i - 1]).normalized;
            var mean = (into + (i == shown.Length - 1 ? Vector3.zero : (shown[i + 1] - shown[i]).normalized)).normalized;
            if (mean != Vector3.zero) way = mean;
            // Each ring is turned as little as can be from the one before, and the first one from what it was.
            var turned = i == 0 ? side : across[i - 1];
            turned -= way * Vector3.Dot(turned, way);
            across[i] = turned.sqrMagnitude > 1e-10f ? turned.normalized : Across(way);
            var other = Vector3.Cross(way, across[i]);
            var ring = i * (sides + 1);
            for (var s = 0; s <= sides; s++)
            {
                var outward = across[i] * round[s].x + other * round[s].y;
                corners[ring + s] = shown[i] + outward * (made.width / 2);
                normals[ring + s] = outward;
                Vector4 along = Vector3.Cross(way, outward) * (turn.x < 0 ? -1 : 1);
                along.w = turn.x < 0 == metre.y < 0 ? 1 : -1;
                tangents[ring + s] = along;
            }
            if (i > 0 && i < shown.Length - 1) continue;
            // The disc of an end.
            var disc = shown.Length * (sides + 1) + (i == 0 ? 0 : sides);
            for (var s = 0; s < sides; s++)
            {
                corners[disc + s] = corners[ring + s];
                normals[disc + s] = i == 0 ? -way : way;
                Vector4 along = across[i];
                along.w = 1;
                tangents[disc + s] = along;
            }
        }
        side = across[0];
        tube.SetVertices(corners);
        tube.SetNormals(normals);
        tube.SetTangents(tangents);
        tube.RecalculateBounds();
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
            var goes = two == null ? gone : two.Place - origin - shown[two.point];
            if (one == null) gone = goes;
            for (var i = one == null ? 0 : one.point; i < (two == null ? shown.Length : two.point); i++)
                shown[i] += one == null || two == null ? gone : Vector3.Lerp(gone, goes, (metres[i] - metres[one.point]) / (metres[two.point] - metres[one.point]));
            (one, gone) = (two, goes);
        }
    }

    // Nothing is made at an image after this: its numbers are changed in place.
    void MakeTube()
    {
        var filter = GetComponent<MeshFilter>();
        // After a cut, the picture is laid as it was.
        if (metre == Vector2.zero) Lay(filter.sharedMesh);
        var count = points.Length;
        (shown, across) = (new Vector3[count], new Vector3[count]);
        var all = count * (sides + 1) + 2 * sides;
        (corners, normals, tangents) = (new Vector3[all], new Vector3[all], new Vector4[all]);
        round = new Vector2[sides + 1];
        for (var s = 0; s <= sides; s++) round[s] = new Vector2(Mathf.Cos(2 * Mathf.PI * (s % sides) / sides), Mathf.Sin(2 * Mathf.PI * (s % sides) / sides));

        var places = new Vector2[all];
        for (var i = 0; i < count; i++)
            for (var s = 0; s <= sides; s++) places[i * (sides + 1) + s] = first + turn * ((float)s / sides) + metre * metres[i];
        for (var s = 0; s < 2 * sides; s++) places[count * (sides + 1) + s] = first + round[s % sides] * (made.width / 2 * metre.magnitude);
        var triangles = new List<int>();
        for (var i = 0; i < count - 1; i++)
            for (var s = 0; s < sides; s++)
            {
                var corner = i * (sides + 1) + s;
                triangles.AddRange(new[] { corner, corner + 1, corner + sides + 1, corner + 1, corner + sides + 2, corner + sides + 1 });
            }
        for (var s = 1; s < sides - 1; s++)
        {
            var disc = count * (sides + 1);
            triangles.AddRange(new[] { disc, disc + s + 1, disc + s, disc + sides, disc + sides + s, disc + sides + s + 1 });
        }
        tube = new Mesh { name = name };
        tube.MarkDynamic();
        tube.SetVertices(corners);
        tube.SetUVs(0, places);
        tube.SetTriangles(triangles, 0);
        // In the place of the mesh at rest, with what it wears.
        filter.sharedMesh = tube;
    }

    // How the picture lies on the mesh at rest, by one triangle between its first two rings. The build says nothing of it, so it
    // is read there: when Unity does not let it be read, the picture is laid in metres.
    void Lay(Mesh rest)
    {
        (first, turn, metre) = (Vector2.zero, new Vector2(Mathf.PI * made.width, 0), new Vector2(0, 1));
        if (rest == null || !rest.isReadable) return;
        var (places, uvs, outs, triangles) = (rest.vertices, rest.uv, rest.normals, rest.triangles);
        if (uvs.Length == 0 || outs.Length == 0) return;
        var way = made.line[1] - made.line[0];
        var step = way.magnitude;
        way /= step;
        var (right, up) = (Across(way), Vector3.Cross(way, Across(way)));

        // Which ring a corner of the side is on, 0 or 1, and -1 for one of an end or of the rest of the rope.
        int RingOf(int corner)
        {
            var place = places[corner] - made.line[0];
            var along = Vector3.Dot(place, way);
            if (Mathf.Abs(Vector3.Dot(outs[corner], way)) > 0.7f || along < -step / 2 || along > 1.5f * step || (place - way * along).magnitude > made.width) return -1;
            return along < step / 2 ? 0 : 1;
        }
        float AngleOf(int corner)
        {
            var place = places[corner] - made.line[RingOf(corner)];
            return Mathf.Rad2Deg * Mathf.Atan2(Vector3.Dot(place, up), Vector3.Dot(place, right));
        }
        for (var t = 0; t < triangles.Length; t++)
        {
            // Two corners on one ring, and the third on the other.
            var (a, b, c) = (triangles[t], triangles[t - t % 3 + (t + 1) % 3], triangles[t - t % 3 + (t + 2) % 3]);
            var (one, two, three) = (RingOf(a), RingOf(b), RingOf(c));
            if (one < 0 || three < 0 || one != two || one == three) continue;
            turn = (uvs[b] - uvs[a]) * (360 / Mathf.DeltaAngle(AngleOf(a), AngleOf(b)));
            metre = (uvs[c] - uvs[a] - turn * (Mathf.DeltaAngle(AngleOf(a), AngleOf(c)) / 360)) / ((three - one) * made.metres[1]);
            // It starts where nothing of the picture is before: its seam, when it has one.
            var least = float.PositiveInfinity;
            for (var i = 0; i < places.Length; i++)
            {
                if (RingOf(i) != 0 || Vector2.Dot(uvs[i], turn) >= least) continue;
                (least, first, side) = (Vector2.Dot(uvs[i], turn), uvs[i], places[i] - made.line[0]);
            }
            return;
        }
    }

    // Any way across another one.
    static Vector3 Across(Vector3 way) => Vector3.Cross(Mathf.Abs(way.y) < 0.9f ? Vector3.up : Vector3.right, way).normalized;

    void OnDestroy()
    {
        foreach (var (joint, _) in joints)
            if (joint != null) Take(joint);
        if (tube != null) Take(tube);
    }

    // At once out of a game, where a test runs it.
    static void Take(UnityEngine.Object made)
    {
        if (Application.isPlaying) Destroy(made);
        else DestroyImmediate(made);
    }
}
