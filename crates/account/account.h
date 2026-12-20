#pragma once
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
// Synchronous, off the UI thread. Buffers borrowed for one call only.
// POST fixed /v2 with bearer. Return bytes written or negative HTTP status.
#ifdef __clang__
#pragma clang assume_nonnull begin
#endif
typedef ptrdiff_t (*Post)(const char *,const void *,size_t,void *,size_t);
char *cantrip_peer(const char *base,const char *request,Post post);
void cantrip_peer_free(char *response);
#ifdef __clang__
#pragma clang assume_nonnull end
#endif
#ifdef __cplusplus
}
#endif
