
using namespace metal;
kernel void composite(texture2d<float,access::read> src [[texture(0)]],
                      texture2d<float,access::write> y [[texture(1)]],
                      texture2d<float,access::write> uv [[texture(2)]],
                      uint2 gid [[thread_position_in_grid]]) {
    if (gid.x >= uv.get_width() || gid.y >= uv.get_height()) return;
    float3 sum = 0;
    constexpr float3 weights(0.299,0.587,0.114);
    for (uint j=0; j<2; j++) for (uint i=0; i<2; i++) {
        uint2 p = gid*2+uint2(i,j);
        float3 rgb = src.read(p).rgb;
        sum += rgb;
        y.write(float4(dot(rgb,weights)),p);
    }
    sum *= 0.25;
    float luma = dot(sum,weights);
    uv.write(float4(0.5+(sum.b-luma)/1.772,0.5+(sum.r-luma)/1.402,0,1),gid);
}
