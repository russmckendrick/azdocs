// Render directly into CoreVideo-backed Metal textures. GPUI's macOS surface
// primitive samples full-range bi-planar 4:2:0, including for non-video content.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <CoreVideo/CoreVideo.h>

@interface AZDistricts : NSObject {
@public
    id<MTLDevice> gpu;
    id<MTLCommandQueue> queue;
    id<MTLRenderPipelineState> scene;
    id<MTLComputePipelineState> resolve;
    id<MTLDepthStencilState> depthState;
    id<MTLBuffer> vertices;
    id<MTLTexture> color, depth;
    CVPixelBufferPoolRef pool;
    CVMetalTextureCacheRef cache;
    CVPixelBufferRef previous, next;
    id<MTLCommandBuffer> pending;
}
@end
@implementation AZDistricts
- (void)dealloc {
    if (previous) CVPixelBufferRelease(previous);
    if (next) CVPixelBufferRelease(next);
    if (pool) CVPixelBufferPoolRelease(pool);
    if (cache) CFRelease(cache);
}
@end

void *az_district_create(const char *source, const void *mesh, size_t length) {
    @autoreleasepool {
        AZDistricts *s = [AZDistricts new];
        s->gpu = MTLCreateSystemDefaultDevice();
        if (!s->gpu || !length) return NULL;
        NSError *error = nil;
        id<MTLLibrary> lib = [s->gpu newLibraryWithSource:[NSString stringWithUTF8String:source] options:nil error:&error];
        if (!lib) { NSLog(@"District shader: %@",error); return NULL; }
        MTLRenderPipelineDescriptor *p = [MTLRenderPipelineDescriptor new];
        p.vertexFunction = [lib newFunctionWithName:@"project"];
        MTLVertexDescriptor *vd = [MTLVertexDescriptor vertexDescriptor];
        for (NSUInteger i=0; i<3; i++) {
            vd.attributes[i].format = MTLVertexFormatFloat4;
            vd.attributes[i].offset = i*16;
            vd.attributes[i].bufferIndex = 0;
        }
        vd.layouts[0].stride = 48;
        p.vertexDescriptor = vd;
        p.fragmentFunction = [lib newFunctionWithName:@"shade"];
        p.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA8Unorm;
        p.depthAttachmentPixelFormat = MTLPixelFormatDepth32Float;
        s->scene = [s->gpu newRenderPipelineStateWithDescriptor:p error:&error];
        if (!s->scene) { NSLog(@"District pipeline: %@",error); return NULL; }
        s->resolve = [s->gpu newComputePipelineStateWithFunction:[lib newFunctionWithName:@"composite"] error:&error];
        if (!s->resolve) { NSLog(@"District resolve: %@",error); return NULL; }
        MTLDepthStencilDescriptor *ds = [MTLDepthStencilDescriptor new];
        ds.depthCompareFunction = MTLCompareFunctionLessEqual;
        ds.depthWriteEnabled = YES;
        s->depthState = [s->gpu newDepthStencilStateWithDescriptor:ds];
        s->queue = [s->gpu newCommandQueue];
        s->vertices = [s->gpu newBufferWithBytes:mesh length:length options:MTLResourceStorageModeShared];
        if (!s->queue || !s->vertices || !s->depthState ||
            CVMetalTextureCacheCreate(NULL,NULL,s->gpu,NULL,&s->cache)) return NULL;
        return (__bridge_retained void *)s;
    }
}
void az_district_drop(void *ptr) { CFBridgingRelease(ptr); }

static BOOL resize(AZDistricts *s, NSUInteger width, NSUInteger height) {
    if (s->pool && s->depth && s->color.width == width && s->color.height == height) return YES;
    if (s->pool) { CVPixelBufferPoolRelease(s->pool); s->pool = NULL; }
    NSDictionary *attrs = @{
        (id)kCVPixelBufferWidthKey:@(width), (id)kCVPixelBufferHeightKey:@(height),
        (id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange),
        (id)kCVPixelBufferIOSurfacePropertiesKey:@{}, (id)kCVPixelBufferMetalCompatibilityKey:@YES
    };
    if (CVPixelBufferPoolCreate(NULL, NULL, (__bridge CFDictionaryRef)attrs, &s->pool)) return NO;
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:width height:height mipmapped:NO];
    td.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    td.storageMode = MTLStorageModePrivate;
    s->color = [s->gpu newTextureWithDescriptor:td];
    td.pixelFormat = MTLPixelFormatDepth32Float;
    td.usage = MTLTextureUsageRenderTarget;
    s->depth = [s->gpu newTextureWithDescriptor:td];
    return s->depth && s->color;
}

// One job in flight. Never wait on the GPU during a GPUI frame. Keep the
// previous image alive while GPUI and the renderer use separate queues.
CVPixelBufferRef az_district_frame(void *ptr, uint32_t w, uint32_t h, const void *uniforms,
                                  size_t bytes, bool *submit, bool *busy) {
    @autoreleasepool {
        AZDistricts *s = (__bridge AZDistricts *)ptr;
        if (s->pending && s->pending.status >= MTLCommandBufferStatusCompleted) {
            if (s->pending.status == MTLCommandBufferStatusError) {
                NSLog(@"District frame: %@",s->pending.error);
                return NULL;
            }
            if (s->previous) CVPixelBufferRelease(s->previous);
            s->previous = s->next;
            s->next = NULL;
            s->pending = nil;
        }
        *submit = *submit && !s->pending;
        if (*submit) {
            if (!resize(s,w,h) || CVPixelBufferPoolCreatePixelBuffer(NULL,s->pool,&s->next)) return NULL;
            CVMetalTextureRef y = NULL, uv = NULL;
            NSDictionary *opts = @{(id)kCVMetalTextureUsage:@(MTLTextureUsageShaderWrite|MTLTextureUsageShaderRead)};
            if (CVMetalTextureCacheCreateTextureFromImage(NULL,s->cache,s->next,(__bridge CFDictionaryRef)opts,MTLPixelFormatR8Unorm,w,h,0,&y)) return NULL;
            if (CVMetalTextureCacheCreateTextureFromImage(NULL,s->cache,s->next,(__bridge CFDictionaryRef)opts,MTLPixelFormatRG8Unorm,w/2,h/2,1,&uv)) {
                CFRelease(y);
                return NULL;
            }
            MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
            pass.colorAttachments[0].texture = s->color;
            pass.colorAttachments[0].loadAction = MTLLoadActionClear;
            pass.colorAttachments[0].storeAction = MTLStoreActionStore;
            pass.colorAttachments[0].clearColor = MTLClearColorMake(0,0,0,0);
            pass.depthAttachment.texture = s->depth;
            pass.depthAttachment.loadAction = MTLLoadActionClear;
            pass.depthAttachment.storeAction = MTLStoreActionDontCare;
            pass.depthAttachment.clearDepth = 1;
            s->pending = [s->queue commandBuffer];
            if (!s->pending) { CFRelease(y); CFRelease(uv); return NULL; }
            id<MTLRenderCommandEncoder> draw = [s->pending renderCommandEncoderWithDescriptor:pass];
            [draw setRenderPipelineState:s->scene];
            [draw setDepthStencilState:s->depthState];
            [draw setVertexBuffer:s->vertices offset:0 atIndex:0];
            [draw setVertexBytes:uniforms length:bytes atIndex:1];
            [draw setFragmentBytes:uniforms length:bytes atIndex:1];
            [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:s->vertices.length/(12*sizeof(float))];
            [draw endEncoding];
            id<MTLComputeCommandEncoder> enc = [s->pending computeCommandEncoder];
            [enc setComputePipelineState:s->resolve];
            [enc setTexture:s->color atIndex:0];
            [enc setTexture:CVMetalTextureGetTexture(y) atIndex:1];
            [enc setTexture:CVMetalTextureGetTexture(uv) atIndex:2];
            [enc setBytes:uniforms length:bytes atIndex:0];
            [enc dispatchThreadgroups:MTLSizeMake((w/2+7)/8,(h/2+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
            [enc endEncoding];
            [s->pending addCompletedHandler:^(id<MTLCommandBuffer> __unused cmd) {
                CFRelease(y); CFRelease(uv);
            }];
            [s->pending commit];
        }
        *busy = s->pending != nil;
        return s->previous ? CVPixelBufferRetain(s->previous) : NULL;
    }
}
