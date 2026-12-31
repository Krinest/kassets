// SPDX-License-Identifier: MIT
// Where a mesh is seen, and nothing else: one flat colour, for a command buffer that is run outside of any pipeline.
Shader "Hidden/Kassets/Outline"
{
    Properties
    {
        _Map ("Map", 2D) = "white" {}
        _Opacity ("Opacity", Float) = 1
        _Least ("Least opacity", Float) = 0
        _Cull ("Cull", Float) = 2
    }
    SubShader
    {
        Pass
        {
            Cull [_Cull]
            ZTest Always
            ZWrite Off
            CGPROGRAM
            #pragma vertex vert
            #pragma fragment frag
            // Without it, the first picture may be that of what stands in for a shader that is not compiled yet.
            #pragma editor_sync_compilation
            #include "UnityCG.cginc"

            sampler2D _Map;
            float4 _Map_ST;
            float _Opacity;
            float _Least;

            struct Point
            {
                float4 position : SV_POSITION;
                float2 uv : TEXCOORD0;
            };

            Point vert(float4 position : POSITION, float2 uv : TEXCOORD0)
            {
                Point p;
                p.position = UnityObjectToClipPos(position);
                // Between the near and the far planes, whatever they are: only what is behind the camera is cut.
                p.position.z = 0.5 * p.position.w;
                p.uv = TRANSFORM_TEX(uv, _Map);
                return p;
            }

            fixed4 frag(Point p) : SV_Target
            {
                clip(tex2D(_Map, p.uv).a * _Opacity - _Least);
                return 1;
            }
            ENDCG
        }
    }
}
